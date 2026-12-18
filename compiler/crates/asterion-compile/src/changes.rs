//! What changed between two versions of a package, and which number of the version has to change
//! with it (PKG-14).

use std::fmt::{self, Display, Formatter};

use crate::surface::Surface;

/// A number of a version, from the one that matters least to the one that matters most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Number {
    /// Nothing that other packages can see changed.
    Third,
    /// Something was added.
    Second,
    /// Code that uses the package may no longer compile.
    First,
}

impl Display for Number {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Third => "third",
            Self::Second => "second",
            Self::First => "first",
        })
    }
}

/// A change that other packages can see.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// The number that it needs.
    pub number: Number,
    /// What changed.
    pub reason: String,
}

impl Surface {
    /// What changed since the version `old`, sorted by the names of the declarations.
    #[must_use]
    pub fn changes_since(&self, old: &Self) -> Vec<Change> {
        let mut changes = Vec::new();
        let first = |reason| Change {
            number: Number::First,
            reason,
        };
        if self.has_foreign_code && !old.has_foreign_code {
            let reason = "the package has `extern` declarations for the first time";
            changes.push(first(reason.to_owned()));
        }
        for (name, before) in &old.declarations {
            match self.declarations.get(name) {
                None => changes.push(first(format!("`{name}` is gone"))),
                Some(now) if now != before => changes.push(first(format!(
                    "`{name}` changed\n    before: {before}\n    now:    {now}"
                ))),
                Some(_) => {}
            }
        }
        let newly_required = self
            .required_trait_functions
            .difference(&old.required_trait_functions);
        let old_traits = newly_required.filter(|name| {
            name.rsplit_once('.')
                .is_some_and(|(trait_name, _)| old.declarations.contains_key(trait_name))
        });
        changes
            .extend(old_traits.map(|name| first(format!("`{name}` now needs an implementation"))));
        for (name, before) in &old.dependencies {
            let now = self.dependencies.get(name).filter(|now| *now != before);
            changes.extend(now.map(|now| {
                first(format!(
                    "`{name}`, whose declarations are part of the public ones, moved from \
                     {before} to {now}"
                ))
            }));
        }
        let used = self.system_effects.difference(&old.system_effects);
        changes.extend(used.map(|effect| Change {
            number: Number::Second,
            reason: format!("the public functions use `{effect}` for the first time"),
        }));
        let names = self.declarations.keys();
        let added = names.filter(|name| !old.declarations.contains_key(*name));
        changes.extend(added.map(|name| Change {
            number: Number::Second,
            reason: format!("`{name}` is new"),
        }));
        changes
    }
}

/// The number that all `changes` together need.
#[must_use]
pub fn number(changes: &[Change]) -> Number {
    let numbers = changes.iter().map(|change| change.number);
    numbers.max().unwrap_or(Number::Third)
}
