//! Warnings about values from outside the program that reach an operation that can panic.

use std::fmt::Write as _;

use asterion_diag::{Diagnostic, Location};
use insta::assert_snapshot;

use crate::program;

fn split(cases: &'static str) -> impl Iterator<Item = &'static str> {
    cases.trim_end_matches('\n').split("\n----\n")
}

/// The diagnostics of one program, each with its second places and notes.
fn diagnostics(text: &str) -> Vec<String> {
    let compilation = program::compile(text);
    let line_of = |location: Location| {
        let span = match location {
            Location::Text(span) => span,
            Location::Node(anchor) => compilation.find(anchor).unwrap(),
        };
        let file = &compilation.files[span.file];
        let line = file.line_column(span.range.start()).line;
        let code = file
            .text()
            .get(usize::from(span.range.start())..usize::from(span.range.end()));
        format!("{line} `{}`", code.unwrap_or_default())
    };
    let describe = |diagnostic: &Diagnostic| {
        let report = diagnostic.report();
        let rule = report
            .rule()
            .map(|rule| rule.to_string())
            .unwrap_or_default();
        let place = line_of(report.location());
        let mut lines = vec![format!(
            "{place} {}[{rule}] {}",
            diagnostic.severity(),
            report.message()
        )];
        for label in report.labels() {
            lines.push(format!("  {}: {}", line_of(label.location), label.message));
        }
        lines.extend(report.notes().iter().map(|note| format!("  note: {note}")));
        lines.join("\n")
    };
    compilation.diagnostics.iter().map(describe).collect()
}

// [TYP-65]
#[test]
fn a_value_from_outside_that_reaches_an_operation_that_can_panic_is_a_warning() {
    let mut report = String::new();
    for case in split(include_str!("../cases/outside_values.txt")) {
        let found = diagnostics(case);
        assert!(!found.is_empty(), "should have a warning:\n{case}");
        writeln!(report, "{case}\n=> {}\n", found.join("\n=> ")).unwrap();
    }
    assert_snapshot!(report);
}

// [TYP-65]
#[test]
fn long_code_and_many_calls_take_no_longer_than_they_should() {
    let read = "import std/system/env (Env)\n\nfn read() -> i32 does Env {\n  \
                i32.parse(Env.arguments().first().unwrap_or(\"1\")).unwrap_or(1)\n}\n\n";
    // Without care, each of these takes twice as long for each step more.
    let doubled = "  n = n + n\n".repeat(100);
    let calls = |count: usize| {
        let functions = (0..count).map(|at| {
            let next = at + 1;
            format!("fn f{at}(n: i32) -> i32 {{ f{next}(n) + f{next}(n) }}\n")
        });
        functions.collect::<String>()
    };
    let code = format!(
        "{read}{}fn f60(n: i32) -> i32 {{ 100 / n }}\n\n\
         fn main() {{\n  let mut n = read()\n{doubled}  if n > 3 {{ print_line(100 / n) }}\n  \
         print_line(f0(read()))\n}}\n",
        calls(60)
    );
    let found = diagnostics(&code);
    assert_eq!(found.len(), 1, "{}", found.join("\n"));
    assert!(found[0].contains("`100 / n`"), "{}", found[0]);
}

// [TYP-65]
#[test]
fn a_checked_value_or_one_that_the_program_made_has_no_warning() {
    for case in split(include_str!("../cases/outside_values_quiet.txt")) {
        let found = diagnostics(case);
        assert!(found.is_empty(), "{case}\n{}", found.join("\n"));
    }
}
