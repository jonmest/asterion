//! `asterion audit`: what each dependency of a program can do, does in it, and may do (PKG-12).

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::{Audited, Program};
use clap::ArgMatches;

use crate::audit::lines::{self, Line};
use crate::audit::needs::{self, Need, Way};
use crate::packages::lock::Mode;
use crate::program::{self, Compiled, Files, Session};
use crate::text;

/// Which files `asterion audit` reads for its arguments.
pub(crate) fn files(arguments: &ArgMatches) -> Files {
    if arguments.get_flag("tests") {
        Files::Everything
    } else {
        Files::Program
    }
}

/// Lists each dependency of the program at `path` with the system effects that its public
/// declarations have, those that the program needs of it, and those that `asterion.toml` allows.
/// With `files` that have tests, it also follows the tests of the package.
pub(crate) fn run(
    path: &Path,
    files: Files,
    library: &Session,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let request = program::Request {
        mode: Mode::Keep,
        files,
        allows: program::Allows::Skipped,
        target: None,
        code: program::Code::Plain,
        library,
    };
    let target = program::Target::Program(path);
    let Some(compiled) = program::compile_files(&target, &request, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(program) = &compiled.compilation.program else {
        return Ok(ExitCode::FAILURE);
    };
    if program.main.is_some() {
        writeln!(out, "{}", text::uses(&compiled.compilation))?;
    }
    if compiled.compilation.audit.is_empty() {
        writeln!(out, "the program has no dependencies")?;
    }
    let nothing = nothing(program, files);
    let audit = &compiled.compilation.audit;
    let width = audit.iter().map(|package| package.name.len()).max();
    let width = width.unwrap_or_default();
    for package in audit {
        let about = about(package, &compiled);
        writeln!(out, "{:width$}  {about}", package.name)?;
        for line in uses(package, nothing, &compiled) {
            writeln!(out, "{:width$}    {line}", "")?;
        }
    }
    Ok(if program::is_allowed(path, &compiled, err)? {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// That nothing was found where the code was followed.
fn nothing(program: &Program, files: Files) -> &'static str {
    let with_tests = files == Files::Everything;
    match (&program.main, with_tests) {
        (Some(_), false) => "`main` does not reach it",
        (Some(_), true) => "neither `main` nor a test reaches it",
        (None, false) => "nothing public here reaches it",
        (None, true) => "nothing public here and no test reaches it",
    }
}

/// What a dependency can do, as part of the line that names it.
fn about(package: &Audited, compiled: &Compiled) -> String {
    let effects = if package.effects.is_empty() {
        "has no system effects".to_owned()
    } else {
        format!("has {}", package.effects.join(", "))
    };
    let foreign = if package.has_foreign_code {
        ", and `extern` declarations"
    } else {
        ""
    };
    let own = compiled.lines.iter().find(|line| line.name == package.name);
    let with = if own.is_some() {
        String::new()
    } else {
        format!(
            ", and comes with {}",
            bringing(package, compiled).join(", ")
        )
    };
    let for_tests = if compiled.only_for_tests.contains(&package.name) {
        ", and is used only by tests"
    } else {
        ""
    };
    format!("{effects}{foreign}{with}{for_tests}")
}

/// The dependencies that the program names and that need a package.
fn bringing(package: &Audited, compiled: &Compiled) -> Vec<String> {
    let names = compiled.places.iter().map(|place| place.name.as_ref());
    let mut places = names.enumerate();
    let index = places.find(|(_, name)| *name == Some(&package.name));
    let lines = compiled.lines.iter();
    let lines = lines.filter(|line| index.is_some_and(|(index, _)| line.brings.contains(&index)));
    lines.map(|line| format!("`{}`", line.name)).collect()
}

/// A line about each effect that the program needs of a dependency, and about each one that is
/// allowed without need.
fn uses(package: &Audited, nothing: &str, compiled: &Compiled) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(line) = compiled.lines.iter().find(|line| line.name == package.name) else {
        return lines;
    };
    let own = compiled.needs.iter();
    let own = own.filter(|need| need.lines.first() == Some(&line.name));
    let is_allowed = |need: &&Need| lines::is_allowed(need, &compiled.lines);
    let (allowed, others): (Vec<_>, Vec<_>) = own.partition(is_allowed);
    for (needs, what) in [(allowed, "allowed"), (others, "not allowed")] {
        for place in needs::together(needs) {
            let is = are(&place.effects);
            let Way { start, end, steps } = &place.first.way;
            let foreign = if place.first.is_foreign {
                "the foreign code "
            } else {
                ""
            };
            lines.push(format!(
                "{is} {what}: {start} reaches {foreign}{end}{steps}"
            ));
        }
    }
    let more = without_need(line, compiled);
    if !more.is_empty() {
        lines.push(format!("{} allowed without need: {nothing}", are(&more)));
    }
    lines
}

/// Such as `` `Clock` and `Http` are ``.
fn are(effects: &[&str]) -> String {
    let is = if effects.len() == 1 { "is" } else { "are" };
    format!("{} {is}", lines::joined(effects))
}

/// The effects that a line allows, and that the program does not need.
fn without_need<'line>(line: &'line Line, compiled: &Compiled) -> Vec<&'line str> {
    let is_needed = |effect: &str| {
        let mut needs = compiled.needs.iter();
        needs.any(|need| need.effect == effect && need.lines.contains(&line.name))
    };
    let allowed = line.allows.iter().map(String::as_str);
    allowed.filter(|effect| !is_needed(effect)).collect()
}
