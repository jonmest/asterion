//! `asterion audit`, and the check that a program trusts the foreign code of its dependencies.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::Audited;

use crate::program;

/// Lists each dependency of the program at `path` with the system effects that its public
/// functions use, and whether it contains `extern` declarations (PKG-12).
pub(crate) fn run(path: &Path, out: &mut impl Write, err: &mut impl Write) -> io::Result<ExitCode> {
    let Some(compiled) = program::compile(path, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    if compiled.compilation.program.is_none() {
        return Ok(ExitCode::FAILURE);
    }
    let audit = &compiled.compilation.audit;
    if audit.is_empty() {
        writeln!(out, "the program has no dependencies")?;
    }
    let width = audit.iter().map(|package| package.name.len()).max();
    let width = width.unwrap_or_default();
    for package in audit {
        let effects = if package.effects.is_empty() {
            "uses no system effects".to_owned()
        } else {
            format!("uses {}", package.effects.join(", "))
        };
        let foreign = if package.has_foreign_code {
            ", and has `extern` declarations"
        } else {
            ""
        };
        writeln!(out, "{:width$}  {effects}{foreign}", package.name)?;
    }
    Ok(ExitCode::SUCCESS)
}

/// What is wrong with the list of trusted packages: a dependency with `extern` declarations that
/// is not in it, or a name in it that is no such dependency (PKG-11).
pub(crate) fn problems(audit: &[Audited], trusted: &[String]) -> Vec<String> {
    let foreign = audit.iter().filter(|package| package.has_foreign_code);
    let foreign: Vec<_> = foreign.map(|package| &package.name).collect();
    let missing = foreign.iter().filter(|name| !trusted.contains(name));
    let missing = missing.map(|name| {
        format!(
            "the dependency `{name}` has `extern` declarations, which can do what no effect \
             shows. To allow that, add it to `foreign` under `[trust]`"
        )
    });
    let wrong = trusted.iter().filter(|name| !foreign.contains(name));
    let wrong = wrong.map(|name| {
        format!(
            "`[trust]` lists `{name}`, which is not a dependency with `extern` declarations. \
             Remove it, so that it is not trusted by mistake later"
        )
    });
    missing.chain(wrong).collect()
}
