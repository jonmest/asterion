//! What changed in the APIs of a package since the accepted ones, and which of the changes need
//! another version (PRG-26).

use std::collections::BTreeSet;

use crate::surface::reading::{self, Meeting};
use crate::surface::wire::{Api, Apis, Shape};

/// The differences between the APIs of a package and the accepted ones.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApiChanges {
    /// Each API that differs, sorted by the names of their effects.
    pub apis: Vec<ApiChange>,
}

/// How one API differs from the accepted one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiChange {
    /// The name of its effect.
    pub name: String,
    /// The lines of the accepted description that are gone.
    pub removed: Vec<String>,
    /// The lines of the description that are new.
    pub added: Vec<String>,
    /// What an older caller cannot use against the service as it is now, each with why.
    pub older: Vec<String>,
    /// What a newer caller cannot use against a service that is not updated yet.
    pub newer: Vec<String>,
    /// Changes that a person has to look at: functions that check a type, and JSON that is
    /// written by hand.
    pub notices: Vec<String>,
    /// What happened to its version.
    pub version: VersionChange,
}

/// What happened to the version of an API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionChange {
    /// It stayed.
    Same(String),
    /// It changed.
    Changed {
        /// The accepted one.
        before: String,
        /// The one in `api` now.
        now: String,
    },
    /// One of the two cannot be read (PRG-25).
    Unknown,
    /// The API was not accepted before.
    New,
    /// The API is gone.
    Gone,
}

impl ApiChange {
    /// Whether the change needs another version that it does not have.
    #[must_use]
    pub fn needs_version(&self) -> bool {
        let is_kept = matches!(
            self.version,
            VersionChange::Same(_) | VersionChange::Unknown | VersionChange::Gone
        );
        is_kept && !self.older.is_empty()
    }
}

impl ApiChanges {
    /// Whether the APIs are the accepted ones.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.apis.is_empty()
    }

    /// The APIs whose changes older callers cannot use, without another version.
    pub fn refused(&self) -> impl Iterator<Item = &ApiChange> {
        self.apis.iter().filter(|api| api.needs_version())
    }
}

impl Apis {
    /// What changed since the APIs `accepted`.
    #[must_use]
    pub fn changes_since(&self, accepted: &Self) -> ApiChanges {
        let names: BTreeSet<&String> = self.apis.keys().chain(accepted.apis.keys()).collect();
        let mut changes = ApiChanges::default();
        for name in names {
            let change = match (accepted.apis.get(name), self.apis.get(name)) {
                (Some(before), Some(now)) => compare(name, before, now),
                (Some(before), None) => ApiChange {
                    older: vec![format!(
                        "the API `{name}` is gone: an older caller gets `Refused` for every call"
                    )],
                    version: VersionChange::Gone,
                    ..change(name, &before.lines(name), &[])
                },
                (None, Some(now)) => ApiChange {
                    version: VersionChange::New,
                    ..change(name, &[], &now.lines(name))
                },
                (None, None) => continue,
            };
            if !change.removed.is_empty() || !change.added.is_empty() {
                changes.apis.push(change);
            }
        }
        changes
    }
}

/// A change without findings yet, with the lines that differ.
fn change(name: &str, before: &[String], now: &[String]) -> ApiChange {
    let removed = before.iter().filter(|line| !now.contains(line));
    let added = now.iter().filter(|line| !before.contains(line));
    ApiChange {
        name: name.to_owned(),
        removed: removed.cloned().collect(),
        added: added.cloned().collect(),
        older: Vec::new(),
        newer: Vec::new(),
        notices: Vec::new(),
        version: VersionChange::Unknown,
    }
}

fn compare(name: &str, before: &Api, now: &Api) -> ApiChange {
    let older = Meeting {
        caller: before,
        service: now,
        caller_name: "an older caller",
        service_name: "the service",
    };
    let newer = Meeting {
        caller: now,
        service: before,
        caller_name: "a newer caller",
        service_name: "an older service",
    };
    let version = match (&before.place, &now.place) {
        (Some(before), Some(now)) if before.version == now.version => {
            VersionChange::Same(now.version.clone())
        }
        (Some(before), Some(now)) => VersionChange::Changed {
            before: before.version.clone(),
            now: now.version.clone(),
        },
        (None, _) | (_, None) => VersionChange::Unknown,
    };
    ApiChange {
        older: [methods(&older), reading::problems(older)].concat(),
        newer: [methods(&newer), unheard(&newer), reading::problems(newer)].concat(),
        notices: notices(before, now),
        version,
        ..change(name, &before.lines(name), &now.lines(name))
    }
}

/// The reads that the caller sends with `GET` and the service takes only with `POST` (PRG-21).
fn methods(meeting: &Meeting<'_>) -> Vec<String> {
    let Meeting {
        caller,
        service,
        caller_name,
        service_name,
    } = meeting;
    let calls = caller.calls.iter();
    let sent = calls.filter(|(operation, call)| {
        let served = service.calls.get(*operation);
        call.only_reads && served.is_some_and(|served| !served.only_reads)
    });
    let sent = sent.map(|(operation, _)| {
        format!(
            "{caller_name} sends `{operation}` with `GET`, as an operation that only reads, and \
             {service_name} takes it only with `POST`: `Refused`"
        )
    });
    sent.collect()
}

/// The parameters that the service does not have. It answers such a call as if they were not there, and
/// nobody is told.
fn unheard(meeting: &Meeting<'_>) -> Vec<String> {
    let service_name = meeting.service_name;
    let mut found = Vec::new();
    for (operation, call) in &meeting.caller.calls {
        let Some(served) = meeting.service.calls.get(operation) else {
            continue;
        };
        for parameter in &call.parameters {
            let name = &parameter.name;
            if !served.parameters.iter().any(|other| other.name == *name) {
                found.push(format!(
                    "{service_name} takes no notice of the parameter `{name}` of `{operation}`, and \
                     nobody is told"
                ));
            }
        }
    }
    found
}

/// The types whose JSON the description cannot see, and whose code changed or is new (PRG-26).
fn notices(before: &Api, now: &Api) -> Vec<String> {
    let mut notices = Vec::new();
    for (name, declared) in &now.types {
        let Some(earlier) = before.types.get(name) else {
            // A checked type in the place of one without a check, such as `String`, looks the
            // same on the way, and can refuse what was accepted.
            if let Shape::Checked(checked) = &declared.shape {
                notices.push(format!(
                    "`{name}` is checked by `{}`, which the accepted API does not have: if it \
                     refuses what was accepted before, the version has to change",
                    checked.function
                ));
            }
            continue;
        };
        match (&earlier.shape, &declared.shape) {
            (Shape::Checked(earlier), Shape::Checked(checked)) if earlier.hash == checked.hash => {}
            (Shape::Checked(_), Shape::Checked(checked)) => notices.push(format!(
                "the function `{}` that checks `{name}` changed: if it accepts less than \
                 before, a caller or a service that is not updated can send what it refuses, \
                 and the version has to change",
                checked.function
            )),
            (_, Shape::Checked(checked)) => notices.push(format!(
                "`{name}` is checked by `{}` now: if it refuses what was accepted before, the \
                 version has to change",
                checked.function
            )),
            (Shape::ByHand(earlier), Shape::ByHand(hash)) if earlier == hash => {}
            (Shape::ByHand(_), _) | (_, Shape::ByHand(_)) => notices.push(format!(
                "the JSON of `{name}`, which is written by hand, may have changed: if an older \
                 caller cannot use it, the version has to change"
            )),
            (
                Shape::Record(_) | Shape::Sum(_) | Shape::Alias(_) | Shape::Checked(_),
                Shape::Record(_) | Shape::Sum(_) | Shape::Alias(_),
            ) => {}
        }
    }
    notices
}
