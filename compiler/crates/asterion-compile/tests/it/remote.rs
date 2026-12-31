//! Types that cannot be sent between two programs, in an effect that another program answers.

use std::fmt::Write;
use std::ops::Range;

use asterion_compile::{Compilation, Dependency, Origin, Package, PackageTargets, Source, Used};
use asterion_diag::{Location, Severity};
use insta::assert_snapshot;

use crate::program;

fn write_report(report: &mut String, case: &str, compilation: &Compilation) {
    writeln!(report, "{case}").unwrap();
    let problems = compilation.diagnostics.iter();
    for diagnostic in problems.filter(|problem| problem.severity() != Severity::Warning) {
        let problem = diagnostic.report();
        let span = match problem.location() {
            Location::Text(span) => span,
            Location::Node(anchor) => compilation.find(anchor).unwrap(),
        };
        let file = &compilation.files[span.file];
        let place = file.line_column(span.range.start());
        let code = file.text().get(Range::<usize>::from(span.range)).unwrap();
        let rule = problem
            .rule()
            .map(|rule| rule.to_string())
            .unwrap_or_default();
        let severity = diagnostic.severity();
        let message = problem.message();
        writeln!(
            report,
            "=> {}:{} {severity}[{rule}] {message}",
            place.line, place.column
        )
        .unwrap();
        writeln!(report, "   at `{code}`").unwrap();
        for label in problem.labels() {
            let span = match label.location {
                Location::Text(span) => span,
                Location::Node(anchor) => compilation.find(anchor).unwrap(),
            };
            let file = &compilation.files[span.file];
            let place = file.line_column(span.range.start());
            let code = file.text().get(Range::<usize>::from(span.range)).unwrap();
            writeln!(
                report,
                "   label at {}:{}: {}",
                place.line, place.column, label.message
            )
            .unwrap();
            writeln!(report, "   at `{code}`").unwrap();
        }
        for note in problem.notes() {
            writeln!(report, "   note: {note}").unwrap();
        }
    }
    writeln!(report).unwrap();
}

/// The cases in `program` and `dependency`, where `program` imports the type of `dependency`.
fn report_dependency(program_text: &str, dependency_text: &str) -> String {
    let source = |module: &str, text: &str| Source {
        path: format!("{module}.ast"),
        module: module.to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    };
    let main = Package {
        excerpts: Vec::new(),
        name: Some("shop".to_owned()),
        line: None,
        dependencies: vec![Dependency {
            name: "model".to_owned(),
            package: 1,
            used: Used::Everywhere,
        }],
        layers: Vec::new(),
        targets: PackageTargets::default(),
        offers: Vec::new(),
        is_fetched: false,
        sources: vec![source("main", program_text)],
    };
    let model = Package {
        excerpts: Vec::new(),
        name: Some("model".to_owned()),
        line: None,
        dependencies: Vec::new(),
        layers: Vec::new(),
        targets: PackageTargets::default(),
        offers: Vec::new(),
        is_fetched: false,
        sources: vec![source("lib", dependency_text)],
    };
    let compilation = program::compile_packages(vec![main, model]);
    let mut report = String::new();
    let case = format!("{program_text}----\n{dependency_text}");
    write_report(&mut report, &case, &compilation);
    report
}

/// An effect that another program answers, with these types and operations.
fn api(types: &str, operations: &str) -> String {
    format!(
        "import std/encoding (Codec, Encode)\n\
         import std/net/remote (Api, CallProblem, Feed)\n{types}\n\
         effect Notes {{\n{operations}}}\n\
         let api: Api = remote.api(\"/api/notes\", version: \"1\")\n"
    )
}

/// The problems with such an effect, without those about names that nothing uses.
fn problems(types: &str, operations: &str) -> String {
    let case = api(types, operations);
    let mut found = String::new();
    write_report(&mut found, "", &program::compile(&case));
    found.trim().to_owned()
}

// [PRG-20]
#[test]
fn a_type_that_cannot_be_sent_is_reported_once_and_its_fix_names_all_derived_traits() {
    let plain = "type Note = { id: i32, title: String }";
    let add = "  fn add(note: Note) -> Note does Fail[CallProblem]\n";
    assert_snapshot!(problems(plain, add));
    let half = "type Note = { id: i32 } deriving (Eq, Encode)";
    assert_snapshot!(problems(half, add));
}

// [PRG-20], [PRG-24]
#[test]
fn what_an_answer_carries_is_what_has_to_be_sent() {
    let types = "type Note = { id: i32 }\ntype Problem = | Missing\ntype Change = | Gone";
    let operations = "  fn get(id: i32) -> Result[Note, Problem] does Fail[CallProblem]\n  \
                      fn changes() -> Feed[Change] does Fail[CallProblem]\n";
    assert_snapshot!(problems(types, operations));
}

// [PRG-20]
#[test]
fn a_nested_type_is_reported_at_the_innermost_type_with_its_path() {
    let types = "type Note = { id: i32 }\ntype Wrapper = { note: Note }";
    let found = [
        "items: Array[Note]",
        "item: Option[Note]",
        "wrapper: Wrapper",
        "found: Option[Result[i32, String]]",
    ]
    .map(|parameter| {
        problems(
            types,
            &format!("  fn a({parameter}) -> Unit does Fail[CallProblem]\n"),
        )
    });
    assert_snapshot!(found.join("\n\n"));
}

// [PRG-20]
#[test]
fn a_type_of_another_package_says_what_to_do() {
    let program = api(
        "import model (Note)\n",
        "  fn add(note: Note) -> i32 does Fail[CallProblem]\n",
    );
    assert_snapshot!(report_dependency(&program, "pub type Note = { id: i32 }\n"));
}

// [PRG-20]
#[test]
fn types_that_can_be_sent_and_an_effect_of_this_program_alone_have_no_problems() {
    let types = "type Note = { title: String } deriving (Codec)";
    let operations = "  fn add(note: Note) -> Result[Unit, String] does Fail[CallProblem]\n  \
                      fn all() -> Map[String, Array[Note]] does Fail[CallProblem]\n";
    assert_eq!(problems(types, operations), "");
    let alone = "type Note = { title: String }\n\
                 pub(pkg) effect Notes { fn add(note: Note, change: fn(Note) -> Note) -> Note }\n\
                 pub(pkg) let api: i32 = 1\n";
    let found = program::compile(&alone.replace("type Note", "pub(pkg) type Note"));
    assert_eq!(program::problems(&found), Vec::<String>::new());
}

// [MOD-42]
#[test]
fn what_the_library_no_longer_has_says_what_to_write() {
    let found = program::compile(
        "import std/net/remote (Problem)\nimport std/net/remote/calling\nimport std/web/page (ask)\n",
    );
    let notes: Vec<_> = found
        .diagnostics
        .iter()
        .map(|found| found.report().notes())
        .collect();
    assert_eq!(
        notes,
        [
            [
                "`Problem` was removed: an operation returns a `Result`, and fails with `CallProblem`"
            ],
            [
                "`std/net/remote/calling` was removed: `asterion api write` writes `at` and `answer` \
              for an effect",
            ],
            ["`ask` was removed: `with notes_api.at(remote.here)` before the call"],
        ]
    );
}
