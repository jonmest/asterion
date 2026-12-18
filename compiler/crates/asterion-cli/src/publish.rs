//! `asterion publish`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::Number;

use crate::program;

/// Compares the package at `path` with an earlier state of it in the folder `earlier`, and says
/// which number of the version has to change, and why (PKG-14).
pub(crate) fn check(
    path: &Path,
    earlier: &Path,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let mut surface = |path| {
        let compiled = program::compile(path, err)?;
        io::Result::Ok(compiled.and_then(|compiled| compiled.compilation.surface))
    };
    let (Some(now), Some(before)) = (surface(path)?, surface(earlier)?) else {
        return Ok(ExitCode::FAILURE);
    };
    let changes = now.changes_since(&before);
    match asterion_compile::number(&changes) {
        Number::Third => writeln!(
            out,
            "other packages see no change: the third number of the version is enough"
        )?,
        number @ (Number::Second | Number::First) => {
            writeln!(out, "the {number} number of the version has to change:")?;
        }
    }
    for change in changes {
        writeln!(out, "  {} number: {}", change.number, change.reason)?;
    }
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
