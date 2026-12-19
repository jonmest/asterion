//! What `deriving (Remote)` on an effect writes, and the effects that it cannot be written for.

use std::fmt::Write;
use std::ops::Range;

use asterion_diag::Location;
use insta::assert_snapshot;

use crate::program;

/// Each program after `----`, with its problems, each with the code that it points at.
fn report(cases: &str) -> String {
    let mut report = String::new();
    for case in cases.trim_end_matches('\n').split("\n----\n") {
        let compilation = program::compile(case);
        writeln!(report, "{case}").unwrap();
        for diagnostic in &compilation.diagnostics {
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
            for note in problem.notes() {
                writeln!(report, "   note: {note}").unwrap();
            }
        }
        writeln!(report).unwrap();
    }
    report
}

const PROBLEMS: &str = r"
type Note = { title: String } deriving (Codec)
effect Notes { fn list() -> Array[Note] } deriving (Codex)
----
effect Notes { fn list() -> i32 } deriving (Eq, Remote)
----
type Note = { title: String } deriving (Codec, Remote)
----
effect Notes[T] { fn list() -> Array[T] } deriving (Remote)
----
effect Notes {} deriving (Remote)
----
effect Notes {
  fn first[T](items: Array[T]) -> Option[T]
  fn count() -> i32
} deriving (Remote)
----
effect Notes {
  fn add(title: local String) -> i32
  fn count() -> i32
} deriving (Remote)
----
effect Notes {
  fn each(visit: fn(String) -> Unit) -> Unit
  fn count() -> i32
} deriving (Remote)
----
import std/console with Console
effect Notes {
  fn add(title: String) -> i32 does Console
  fn remove(id: i32) -> Unit does (Fail[String], Console)
  fn count() -> i32
} deriving (Remote)
----
effect Notes {
  fn through(id: i32) -> i32
  fn serve() -> Unit
  fn count() -> i32
} deriving (Remote)
----
effect Notes {
  fn item_2() -> i32
  fn item2() -> i32
  fn add(title: String) -> i32 does (Fail[String], Fail[i32])
} deriving (Remote)
----
type Note = { title: String }
effect Notes { fn add(note: Note) -> i32 } deriving (Remote)
----
type Note = { title: String } deriving (Encode)
effect Notes { fn latest() -> Note } deriving (Remote)
----
type Problem = | Missing
effect Notes { fn remove(id: i32) -> Unit does Fail[Problem] } deriving (Remote)
----
effect Notes { fn count() -> i32 } deriving (Remote)
type NotesCall = | Count
";

// [PRG-20], [TYP-24]
#[test]
fn what_cannot_be_derived_is_reported_at_the_operation() {
    assert_snapshot!(report(PROBLEMS));
}

const VALID: &str = r#"
/// `remote` is a function here. The code that `deriving (Remote)` writes uses `std/remote` all the
/// same, and the module does not import it.
fn remote() -> i32 { 1 }

pub type Stats = { notes: i32 } deriving (Eq, Debug, Codec)

pub effect Notes {
  fn stats() -> Stats
  fn add_many(titles: Array[String]) -> Unit does Fail[String]
} deriving (Remote)

/// A second effect of the module has its own `through` and `serve`.
effect Clock {
  fn now() -> i64
} deriving (Remote)

fn main() -> Unit {
  let call = NotesCall.AddMany { titles: ["tea"] }
  assert(call != NotesCall.Stats && ClockCall.Now == ClockCall.Now && remote() == 1)
}

/// The calls of `Notes` go through `serve` in the same process.
fn served() -> Stats does Notes {
  match try Notes.through(fn(call) Notes.serve(call), fn() Notes.stats()) {
    Ok(stats) => stats
    Err(_) => Stats { notes: 0 }
  }
}

fn now() -> i64 does Clock {
  (try Clock.through(fn(call) Clock.serve(call), fn() Clock.now())).unwrap_or(0)
}
"#;

// [PRG-20], [EXP-40]
#[test]
fn derived_declarations_need_no_import_and_do_not_clash() {
    let compilation = program::compile(VALID);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
}
