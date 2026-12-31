//! `asterion publish --check --against`: compares two states of a package (PKG-14).

use std::cmp::Ordering;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::{Change, Number, Surface};

use crate::packages::lock::Mode;
use crate::packages::version::{Numbers, Requirement, Version};
use crate::program::{self, Compiled, Session};
use crate::text;

/// A state of a package: what other packages see of it, and the version that it says.
pub(crate) struct State {
    surface: Surface,
    version: Option<Version>,
    /// The versions of `asterion` that it is for (PKG-33).
    asterion: Option<Requirement>,
    /// Where its code uses `echo` or `todo`, as a sentence (PRG-77).
    pub(crate) unfinished: Option<String>,
}

impl State {
    fn of(compiled: Compiled) -> Option<Self> {
        let unfinished = text::unfinished(&compiled.compilation);
        Some(Self {
            surface: compiled.compilation.surface?,
            version: compiled.version,
            asterion: compiled.asterion,
            unfinished,
        })
    }

    /// The change that this state is for versions of `asterion` that `before` was not for, so that
    /// whoever has one of those cannot use it any more (PKG-14).
    fn other_asterion(&self, before: &Self) -> Option<Change> {
        let (now, before) = (self.asterion.as_ref()?, before.asterion.as_ref()?);
        (!now.agrees_with(before)).then(|| Change {
            number: Number::First,
            reason: format!("the package is for Asterion {now}, and was for {before}"),
        })
    }
}

/// What changed between two states of a package.
pub(crate) struct Comparison {
    pub(crate) changes: Vec<Change>,
    pub(crate) before: Option<Version>,
    pub(crate) now: Option<Version>,
}

impl Comparison {
    /// The lowest version that the changes allow, if the package says a lower one (PKG-14).
    /// `None` also if one of the states has no version, because there is nothing to check then.
    pub(crate) fn needed(&self) -> Option<Numbers> {
        let number = asterion_compile::number(&self.changes);
        let (before, now) = (self.before.as_ref()?, self.now.as_ref()?);
        let least = before.least_after(number, now)?;
        // A version with a tag counts as its numbers, but comes before the one without it.
        let is_behind = now < before || (now == before && !self.changes.is_empty());
        let too_low = is_behind || !now.at_least(least);
        too_low.then_some(least)
    }

    /// Writes each change with the number that it needs.
    pub(crate) fn list(&self, out: &mut impl Write) -> io::Result<()> {
        list(&self.changes, out)
    }
}

/// The state of the package at `path`. `None` if it has errors, which are then shown.
pub(crate) fn state(path: &Path, mode: Mode, err: &mut impl Write) -> io::Result<Option<State>> {
    let Some(compiled) = program::compile_as(path, mode, &Session::new(), err)? else {
        return Ok(None);
    };
    Ok(State::of(compiled))
}

/// The state of the package from Git in `folder`, which is inside `checkout`, using the lock file
/// in `lock`. `None` if it has errors, which are then shown.
pub(crate) fn state_fetched(
    folder: &Path,
    checkout: &Path,
    lock: &Path,
    mode: Mode,
    err: &mut impl Write,
) -> io::Result<Option<State>> {
    let Some(compiled) = program::compile_fetched(folder, checkout, lock, mode, err)? else {
        return Ok(None);
    };
    Ok(State::of(compiled))
}

/// What changed from the state `before` to the state `now`.
pub(crate) fn compare(now: &State, before: &State) -> Comparison {
    let mut changes = now.surface.changes_since(&before.surface);
    changes.extend(now.other_asterion(before));
    Comparison {
        changes,
        before: before.version.clone(),
        now: now.version.clone(),
    }
}

/// A version that is too low for what changed between two states of a package.
pub(crate) struct TooLow {
    /// The version of the state before the move.
    pub(crate) before: Version,
    /// The version of the state after the move.
    pub(crate) now: Version,
    /// What the version after the move has to be at least.
    pub(crate) least: Numbers,
}

/// Why two states of a package from Git cannot be compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompareError {
    /// One of them has no `version`, which a package from Git needs (PKG-13).
    NoVersion,
}

/// Whether the version of `now` fits what changed since `before`, in the order of the move.
/// `None` if it fits. If the versions are equal, `before` is the earlier state. An error if one
/// state has no version, which a package from Git does not allow (PKG-13).
pub(crate) fn too_low(now: &State, before: &State) -> Result<Option<TooLow>, CompareError> {
    let (Some(now_version), Some(before_version)) = (now.version.as_ref(), before.version.as_ref())
    else {
        return Err(CompareError::NoVersion);
    };
    let comparison = compare(now, before);
    if comparison.changes.is_empty() {
        return Ok(None);
    }
    let number = asterion_compile::number(&comparison.changes);
    let Some(least) = before_version.least_after(number, now_version) else {
        return Ok(None);
    };
    let too_low = now_version <= before_version || !now_version.at_least(least);
    Ok(too_low.then(|| TooLow {
        before: before_version.clone(),
        now: now_version.clone(),
        least,
    }))
}

/// Compares the package at `path` with an earlier state of it in the folder `earlier`. Says which
/// number of the version has to change, and why, and fails if the version of the package is too
/// low for that (PKG-14).
pub(crate) fn check(
    path: &Path,
    earlier: &Path,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let now = state(path, Mode::Keep, err)?;
    // The folder of the earlier state is only read.
    let before = state(earlier, Mode::Leave, err)?;
    let (Some(now), Some(before)) = (now, before) else {
        return Ok(ExitCode::FAILURE);
    };
    let comparison = compare(&now, &before);
    describe(&comparison.changes, out)?;
    let (Some(before), Some(now)) = (&comparison.before, &comparison.now) else {
        return Ok(ExitCode::SUCCESS);
    };
    if let Some(least) = comparison.needed() {
        let needs = match now.cmp(before) {
            // Nothing changed, so the same version would do.
            Ordering::Less if comparison.changes.is_empty() => format!("{before} or higher"),
            Ordering::Less | Ordering::Equal | Ordering::Greater => before.needs_after(least),
        };
        writeln!(
            err,
            "the version {now} is too low after {before}, because of these changes: it has to be \
             {needs}"
        )?;
        return Ok(ExitCode::FAILURE);
    }
    writeln!(
        out,
        "the version {now} is right for these changes after {before}"
    )?;
    Ok(ExitCode::SUCCESS)
}

/// Says which number of the version has to change, and why.
pub(crate) fn describe(changes: &[Change], out: &mut impl Write) -> io::Result<()> {
    match asterion_compile::number(changes) {
        Number::Third => writeln!(
            out,
            "nothing changed for other packages, so it is enough to raise the third number of the \
             version"
        )?,
        number @ (Number::Second | Number::First) => {
            writeln!(
                out,
                "raise the {number} number of the version, because of these changes:"
            )?;
        }
    }
    list(changes, out)
}

/// Writes each change with the number that it needs.
fn list(changes: &[Change], out: &mut impl Write) -> io::Result<()> {
    for change in changes {
        writeln!(out, "  {} number: {}", change.number, change.reason)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use asterion_compile::{Change, Number, Surface};

    use super::{CompareError, Comparison, State, compare, too_low};
    use crate::packages::version::{Requirement, Version};

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    // [PKG-13]
    #[test]
    fn a_state_without_a_version_is_not_compared() {
        let state = |version: Option<&str>| State {
            surface: Surface::default(),
            version: version.map(self::version),
            asterion: None,
            unfinished: None,
        };
        let with = state(Some("1.0.0"));
        let without = state(None);
        assert_eq!(
            too_low(&with, &without).err(),
            Some(CompareError::NoVersion)
        );
        assert_eq!(
            too_low(&without, &with).err(),
            Some(CompareError::NoVersion)
        );
        assert!(too_low(&with, &with).is_ok_and(|found| found.is_none()));
    }

    // [PKG-14], [PKG-33]
    #[test]
    fn a_package_for_an_asterion_that_is_not_compatible_needs_a_new_first_number() {
        let state = |asterion: Option<&str>| State {
            surface: Surface::default(),
            version: Some(version("1.0.0")),
            asterion: asterion.map(|text| Requirement::parse(text).unwrap()),
            unfinished: None,
        };
        let changes = |now, before| compare(&state(now), &state(before)).changes;
        let other = changes(Some("0.2"), Some("0.1"));
        let reason = "the package is for Asterion 0.2, and was for 0.1";
        let expected = Change {
            number: Number::First,
            reason: reason.to_owned(),
        };
        assert_eq!(other, [expected]);
        for (now, before) in [
            (Some("0.1.3"), Some("0.1")),
            (Some("0.2"), None),
            (None, Some("0.1")),
        ] {
            assert_eq!(changes(now, before), []);
        }
    }

    // [PKG-14]
    #[test]
    fn a_version_that_is_too_low_for_the_change_is_needed() {
        let lower = Comparison {
            changes: Vec::new(),
            before: Some(version("2.0.0")),
            now: Some(version("2.0.0-beta.1")),
        };
        assert_eq!(
            lower.needed().map(|numbers| numbers.to_string()),
            Some("2.0.0".to_owned())
        );
        let equal = Comparison {
            changes: vec![Change {
                number: Number::First,
                reason: "a declaration changed".to_owned(),
            }],
            before: Some(version("2.0.0-beta.1")),
            now: Some(version("2.0.0-beta.1")),
        };
        assert_eq!(
            equal.needed().map(|numbers| numbers.to_string()),
            Some("3.0.0".to_owned())
        );
    }
}
