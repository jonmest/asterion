//! `asterion audit`, and the check that a program trusts the foreign code of its dependencies.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::Audited;

use crate::packages;
use crate::program::{self, Files};

/// Lists each dependency of the program at `path` with the system effects that its public
/// functions use, and whether it contains `extern` declarations (PKG-12).
pub(crate) fn run(path: &Path, out: &mut impl Write, err: &mut impl Write) -> io::Result<ExitCode> {
    let Some(compiled) = program::compile_for_audit(path, err)? else {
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
        let trusted = compiled.trusted.contains(&package.name);
        let foreign = if package.has_foreign_code {
            ", and has `extern` declarations"
        } else {
            ""
        };
        let untrusted = if package.has_foreign_code && !trusted {
            ", and is not trusted"
        } else {
            ""
        };
        let for_tests = if compiled.only_for_tests.contains(&package.name) {
            ", and is used only by tests"
        } else {
            ""
        };
        let line = format!(
            "{:width$}  {effects}{foreign}{untrusted}{for_tests}",
            package.name
        );
        writeln!(out, "{line}")?;
    }
    let problems = problems(
        audit,
        &compiled.trusted,
        &compiled.only_for_tests,
        Files::Program,
    );
    if problems.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let file = path.join(packages::manifest::FILE);
    for problem in problems {
        writeln!(err, "{}: {problem}", file.display())?;
    }
    Ok(ExitCode::FAILURE)
}

/// What is wrong with the list of trusted packages: a dependency with `extern` declarations that
/// is not in it, or a name in it that is no such dependency (PKG-11).
pub(crate) fn problems(
    audit: &[Audited],
    trusted: &[String],
    only_for_tests: &[String],
    files: Files,
) -> Vec<String> {
    let foreign = audit.iter().filter(|package| package.has_foreign_code);
    let names: Vec<_> = foreign.clone().map(|package| &package.name).collect();
    let missing = foreign.filter(|package| !trusted.contains(&package.name));
    let missing = missing.filter(|package| match files {
        Files::Program => !only_for_tests.contains(&package.name),
        Files::WithTests => true,
    });
    let missing = missing.map(|package| {
        let name = &package.name;
        let modules = package.foreign_modules.iter();
        let modules: Vec<_> = modules.map(|module| format!("`{module}`")).collect();
        format!(
            "the dependency `{name}` has `extern` declarations (in {}), which can do what no \
             effect shows. To allow that, add it to `foreign` under `[trust]`",
            modules.join(", ")
        )
    });
    let wrong = trusted.iter().filter(|name| !names.contains(name));
    let wrong = wrong.map(|name| {
        format!(
            "`[trust]` lists `{name}`, which is not a dependency with `extern` declarations. \
             Remove it, so that it is not trusted by mistake later"
        )
    });
    missing.chain(wrong).collect()
}
