use std::fmt::Write;
use std::iter;
use std::path::{Path, PathBuf};

use asterion_compile::{Excerpt, Library, Origin, Package, Source};
use asterion_diag::Severity;

use super::blocks::{self, Block};
use super::programs::{self, Program, Use};
use super::sessions;
use crate::commands;
use crate::files::folder;

/// A file of the repository.
pub(super) fn repository(path: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    root.join(path)
}

fn blocks_of(document: &str) -> Vec<Block> {
    let text = String::from_utf8(folder::read(&repository(document))).unwrap();
    blocks::find(&text)
}

/// One of several tests that share the work for a document, so that none of them takes long.
#[derive(Clone, Copy)]
struct Share {
    number: usize,
    of: usize,
}

impl Share {
    const WHOLE: Self = Self { number: 0, of: 1 };

    fn take<T>(self, all: Vec<T>) -> Vec<T> {
        let mine = all.into_iter().skip(self.number);
        mine.step_by(self.of).collect()
    }
}

/// Compiles the programs of a document that do not run, and those with a mistake.
fn compile(document: &str, share: Share) {
    let library = Library::new();
    let mut wrong = String::new();
    let all = programs::find(&blocks_of(document)).into_iter();
    let all = all.filter(|program| program.used != Use::Test);
    for program in share.take(all.collect()) {
        let found = match &program.used {
            Use::Test | Use::Compile | Use::Warned => problems(&library, &program),
            Use::Wrong { rule, message } => {
                differences(&problems(&library, &program), rule, message)
            }
        };
        if !found.is_empty() {
            let found = found.join("\n  ");
            writeln!(wrong, "{document}:{}:\n  {found}", program.line).unwrap();
        }
    }
    assert_eq!(wrong, "", "{wrong}");
}

/// Runs the statements and the tests in a document, in a folder with this name.
fn run(document: &str, name: &str, share: Share) {
    let all = programs::find(&blocks_of(document)).into_iter();
    let all = all.filter(|program| program.used == Use::Test);
    let all = share.take(all.collect());
    assert!(!all.is_empty(), "{document} has no code that runs");
    let problems = failures(&all, name);
    assert_eq!(problems, "", "{problems}");
}

/// Runs the commands in a document.
fn run_commands(document: &str) {
    let mut problems = String::new();
    for (line, session) in sessions::find(&blocks_of(document)) {
        let problem = sessions::difference(&session, line);
        if !problem.is_empty() {
            writeln!(problems, "{document}:{line}:\n{problem}").unwrap();
        }
    }
    assert_eq!(problems, "", "{problems}");
}

/// The errors and warnings of a program as the terminal shows them, without the code.
fn problems(library: &Library, program: &Program) -> Vec<String> {
    let source = Source {
        path: "main.ast".to_owned(),
        module: "main".to_owned(),
        text: program.code.clone(),
        origin: Origin::Source,
    };
    let mut package = Package::default();
    match Excerpt::program(source.clone()) {
        Some(lines) => package.excerpts.push(lines),
        None => package.sources.push(source),
    }
    let compiled = asterion_compile::compile_packages(library, vec![package]);
    let shown = compiled.diagnostics.iter().filter(|diagnostic| {
        // The document says that the program has a warning.
        diagnostic.severity() == Severity::Error || program.used == Use::Compile
    });
    let lines = shown.flat_map(|diagnostic| {
        let report = diagnostic.report();
        let rule = report.rule().map(|rule| rule.to_string());
        let kind = diagnostic.severity();
        let error = format!("{kind}[{}]: {}", rule.unwrap_or_default(), report.message());
        let notes = report.notes().iter().map(|note| format!("= note: {note}"));
        iter::once(error).chain(notes).collect::<Vec<_>>()
    });
    lines.collect()
}

/// What is wrong with a program with a mistake: it has none, or another one than the document says.
fn differences(errors: &[String], rule: &str, message: &[String]) -> Vec<String> {
    let error = format!("error[{rule}]: ");
    let has_rule = errors.iter().any(|line| line.starts_with(&error));
    let missing = message.iter().filter(|line| !errors.contains(line));
    let missing: Vec<_> = missing.map(|line| format!("no line `{line}`")).collect();
    if has_rule && missing.is_empty() {
        return Vec::new();
    }
    let expected = iter::once(format!("expected {rule}, and got:"));
    let found = expected.chain(errors.iter().cloned()).chain(missing);
    found.collect()
}

/// Runs programs as the tests of one package, and gives what `asterion test` says about failures.
fn failures(all: &[Program], name: &str) -> String {
    let folder = folder::empty(name);
    folder::write(
        &folder.join("asterion.toml"),
        "[package]\nname = \"documents\"\ntargets = [\"native\"]\n",
    );
    for program in all {
        let module = format!("line_{}.ast", program.line);
        folder::write(&folder.join("src").join(module), &program.as_module());
    }
    let outcome = commands::asterion(&["test"], &folder);
    if outcome.code == Some(0) && outcome.errors.is_empty() {
        return String::new();
    }
    let passed = |line: &&str| !line.starts_with("ok ");
    let results: Vec<_> = outcome.output.lines().filter(passed).collect();
    format!("{}{}\n", outcome.errors, results.join("\n"))
}

// [GRD-19]
#[test]
fn commands_in_the_start_write_what_it_shows() {
    run_commands("docs/0-start.md");
}

// [GRD-19]
#[test]
fn programs_of_the_guide_1_of_2_compile() {
    compile("docs/1-language.md", Share { number: 0, of: 2 });
}

// [GRD-19]
#[test]
fn programs_of_the_guide_2_of_2_compile() {
    compile("docs/1-language.md", Share { number: 1, of: 2 });
}

// [GRD-19]
#[test]
fn code_of_the_guide_1_of_3_does_what_it_says() {
    run("docs/1-language.md", "guide_1", Share { number: 0, of: 3 });
}

// [GRD-19]
#[test]
fn code_of_the_guide_2_of_3_does_what_it_says() {
    run("docs/1-language.md", "guide_2", Share { number: 1, of: 3 });
}

// [GRD-19]
#[test]
fn code_of_the_guide_3_of_3_does_what_it_says() {
    run("docs/1-language.md", "guide_3", Share { number: 2, of: 3 });
}

// [GRD-19]
#[test]
fn programs_of_the_guide_for_services_1_of_2_compile() {
    compile("docs/8-services.md", Share { number: 0, of: 2 });
}

// [GRD-19]
#[test]
fn programs_of_the_guide_for_services_2_of_2_compile() {
    compile("docs/8-services.md", Share { number: 1, of: 2 });
}

// [GRD-19]
#[test]
fn code_of_the_guide_for_services_does_what_it_says() {
    run("docs/8-services.md", "services_tests", Share::WHOLE);
}

// [GRD-19]
#[test]
fn commands_in_the_page_about_tools_write_what_it_shows() {
    run_commands("docs/7-tools.md");
}

// [GRD-19]
#[test]
fn the_mistakes_are_mistakes_and_what_to_write_is_right() {
    compile("docs/9-mistakes.md", Share::WHOLE);
    run("docs/9-mistakes.md", "mistakes_tests", Share::WHOLE);
}

// [GRD-19]
#[test]
fn every_block_of_the_other_documents_is_checked() {
    for document in ["README.md", "docs/0-start.md", "docs/7-tools.md"] {
        let programs = programs::find(&blocks_of(document));
        let lines: Vec<_> = programs.iter().map(|program| program.line).collect();
        assert_eq!(lines, [0_usize; 0], "{document}: show a part of a file");
    }
}
