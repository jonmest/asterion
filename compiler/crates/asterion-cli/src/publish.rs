//! `asterion publish`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::{Change, Number, Surface};

use crate::packages::lock::Mode;
use crate::packages::version::{Numbers, Version};
use crate::program;

/// A state of a package: what other packages see of it, and the version that it says.
pub(crate) struct State {
    surface: Surface,
    version: Option<Version>,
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
        (now.numbers() < least).then_some(least)
    }

    /// Writes each change with the number that it needs.
    pub(crate) fn list(&self, out: &mut impl Write) -> io::Result<()> {
        for change in &self.changes {
            writeln!(out, "  {} number: {}", change.number, change.reason)?;
        }
        Ok(())
    }
}

/// The state of the package at `path`. `None` if it has errors, which are then shown.
pub(crate) fn state(path: &Path, mode: Mode, err: &mut impl Write) -> io::Result<Option<State>> {
    let Some(compiled) = program::compile_as(path, mode, err)? else {
        return Ok(None);
    };
    let version = compiled.version.clone();
    let surface = compiled.compilation.surface;
    Ok(surface.map(|surface| State { surface, version }))
}

/// What changed from the state `before` to the state `now`.
pub(crate) fn compare(now: &State, before: &State) -> Comparison {
    Comparison {
        changes: now.surface.changes_since(&before.surface),
        before: before.version.clone(),
        now: now.version.clone(),
    }
}

/// A version that is too low for what changed between two states of a package.
pub(crate) struct TooLow {
    pub(crate) lower: Version,
    pub(crate) higher: Version,
    /// What the higher one has to be at least.
    pub(crate) least: Numbers,
}

/// Whether the versions of two states of a package fit what changed between them, whichever of
/// them is the newer one. `None` if they fit, or if one of them has no version.
pub(crate) fn too_low(one: &State, other: &State) -> Option<TooLow> {
    let (lower, higher) = if one.version <= other.version {
        (one, other)
    } else {
        (other, one)
    };
    let least = compare(higher, lower).needed()?;
    Some(TooLow {
        lower: lower.version.clone()?,
        higher: higher.version.clone()?,
        least,
    })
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
    match asterion_compile::number(&comparison.changes) {
        Number::Third => writeln!(
            out,
            "other packages see no change: the third number of the version is enough"
        )?,
        number @ (Number::Second | Number::First) => {
            writeln!(out, "the {number} number of the version has to change:")?;
        }
    }
    comparison.list(out)?;
    let (Some(before), Some(now)) = (&comparison.before, &comparison.now) else {
        return Ok(ExitCode::SUCCESS);
    };
    if let Some(least) = comparison.needed() {
        writeln!(
            err,
            "the version is {now}, and the earlier one is {before}: it has to be at least {least}"
        )?;
        return Ok(ExitCode::FAILURE);
    }
    writeln!(out, "the version {now} is high enough after {before}")?;
    Ok(ExitCode::SUCCESS)
}

/// Says that packages cannot be published yet.
pub(crate) fn not_yet(err: &mut impl Write) -> io::Result<ExitCode> {
    writeln!(
        err,
        "packages cannot be published yet. `asterion publish --check --against <folder>` \
         compares a package with an earlier state of it"
    )?;
    Ok(ExitCode::FAILURE)
}
