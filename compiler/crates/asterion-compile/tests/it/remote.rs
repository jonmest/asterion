//! What `deriving (Remote)` on an effect writes, and the effects that it cannot be written for.

use std::fmt::Write;
use std::ops::Range;

use asterion_compile::{Compilation, Dependency, Origin, Package, PackageTargets, Source, Used};
use asterion_diag::Location;
use insta::assert_snapshot;

use crate::program;

/// Each program after `----`, with its problems, each with the code that it points at.
fn report(cases: &str) -> String {
    let mut report = String::new();
    for case in cases.trim_end_matches('\n').split("\n----\n") {
        let compilation = program::compile(case);
        write_report(&mut report, case, &compilation);
    }
    report
}

fn write_report(report: &mut String, case: &str, compilation: &Compilation) {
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

const PROBLEMS: &str = r"
import std/encoding (Codec)
type Note = { title: String } deriving (Codec)
effect Notes { fn list() -> Array[Note] } deriving (Codex)
----
effect Notes { fn list() -> i32 } deriving (Eq, Remote)
----
import std/encoding (Codec)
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
import std/encoding (Encode)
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

const SHORT_FORMS: &str = r#"
import std/net/remote (Api)
effect Stock {
  fn at(item: String) -> i32
  fn route(item: String) -> i32
  fn answered(item: String) -> i32
  fn exchange(item: String) -> i32
  fn listen(item: String) -> i32
  fn count() -> i32
} deriving (Remote)
fn api() -> Api { remote.api("/api/stock", version: "1") }
----
effect Stock { fn count() -> i32 } deriving (Remote)
fn main() -> Unit {
  let _ = Stock.at
  let _ = Stock.route
}
----
effect Stock { fn count() -> i32 } deriving (Remote)
/// Not the `api` of an API: it gives no `Api`.
fn api() -> String { "/api/stock" }
fn main() -> Unit {
  let _ = Stock.exchange
}
"#;

// [PRG-20]
#[test]
fn the_short_forms_need_their_names_and_a_function_api() {
    assert_snapshot!(report(SHORT_FORMS));
}

const VALID: &str = r#"import std/encoding (Codec)

/// `remote` is a function here. The code that `deriving (Remote)` writes uses `std/net/remote` all the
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
  match Notes.through(fn(call) Notes.serve(call), fn() Notes.stats()) {
    Ok(stats) => stats
    Err(_) => Stats { notes: 0 }
  }
}

fn now() -> i64 does Clock {
  Clock.through(fn(call) Clock.serve(call), fn() Clock.now()).unwrap_or(0)
}
"#;

// [PRG-20], [EXP-40]
#[test]
fn derived_declarations_need_no_import_and_do_not_clash() {
    let compilation = program::compile(VALID);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
}

const CALL_TYPE: &str = r"
type Note = { id: i32, title: String }
effect Notes { fn add(note: Note) -> i32 } deriving (Remote)
----
type Note = { id: i32, title: String } deriving (Eq)
effect Notes { fn add(note: Note) -> i32 } deriving (Remote)
";

// [PRG-20]
#[test]
fn a_type_of_a_call_is_reported_once_and_its_fix_names_all_derived_traits() {
    assert_snapshot!(report(CALL_TYPE));
}

const ANSWER_TYPE: &str = r"
type Note = { id: i32, title: String }
type Problem = | Missing
effect Notes { fn get(id: i32) -> Note does Fail[Problem] } deriving (Remote)
----
import std/encoding (Encode)
type Note = { id: i32, title: String } deriving (Encode)
effect Notes { fn latest() -> Note } deriving (Remote)
";

// [PRG-20]
#[test]
fn a_type_of_a_result_or_a_failure_is_reported_once() {
    assert_snapshot!(report(ANSWER_TYPE));
}

const SEVERAL_OPERATIONS: &str = r"
type Note = { id: i32 }
effect Notes {
  fn add(note: Note) -> i32
  fn update(id: i32, note: Note) -> Unit
  fn list() -> Array[Note]
} deriving (Remote)
";

// [PRG-20]
#[test]
fn a_type_of_several_operations_is_reported_at_its_first_use() {
    assert_snapshot!(report(SEVERAL_OPERATIONS));
}

const LIBRARY_TYPE: &str = r"
effect Notes { fn get(id: i32) -> Result[i32, String] } deriving (Remote)
";

const DEPENDENCY_PROGRAM: &str = r"
import model (Note)

effect Notes { fn add(note: Note) -> i32 } deriving (Remote)
";

const DEPENDENCY_TYPE: &str = "pub type Note = { id: i32 }\n";

// [PRG-20]
#[test]
fn a_type_of_another_package_or_the_library_says_what_to_do() {
    let library = report(LIBRARY_TYPE);
    let dependency = report_dependency(DEPENDENCY_PROGRAM, DEPENDENCY_TYPE);
    assert_snapshot!(format!("{library}{dependency}"));
}

const NESTED_TYPES: &str = r"
type Note = { id: i32 }
effect Notes { fn a(items: Array[Note]) -> Unit } deriving (Remote)
----
type Note = { id: i32 }
effect Notes { fn b(item: Option[Note]) -> Unit } deriving (Remote)
----
type Note = { id: i32 }
type Wrapper = { note: Note }
effect Notes { fn add(wrapper: Wrapper) -> i32 } deriving (Remote)
";

// [PRG-20]
#[test]
fn a_nested_type_is_reported_at_the_innermost_type_with_its_path() {
    assert_snapshot!(report(NESTED_TYPES));
}

const STREAM_PROBLEMS: &str = r"
import std/net/remote (Feed)
effect Notes {
  fn add_all(titles: Feed[String]) -> Unit
  fn count() -> i32
} deriving (Remote)
----
import std/net/remote (Feed)
effect Notes {
  fn maybe() -> Option[Feed[String]]
  fn pages() -> Feed[Feed[String]]
  fn count() -> i32
} deriving (Remote)
----
import std/net/remote (Feed)
effect Notes {
  fn changes() -> Feed[String] does Fail[String]
  fn count() -> i32
} deriving (Remote)
----
import std/net/remote (Feed)
type Note = { title: String }
effect Notes { fn changes() -> Feed[Note] } deriving (Remote)
";

// [PRG-24]
#[test]
fn what_cannot_be_derived_for_a_stream_is_reported_at_the_operation() {
    assert_snapshot!(report(STREAM_PROBLEMS));
}

const VALID_STREAMS: &str = r#"
import std/net/remote (Feed)

pub effect Notes {
  fn changes(query: String) -> Feed[String]
  fn count() -> i32
} deriving (Remote)

fn main() -> Unit {
  assert(NotesCall.Changes { query: "tea" } != NotesCall.Count)
}
"#;

// [PRG-24]
#[test]
fn an_operation_that_gives_a_stream_is_derived() {
    let compilation = program::compile(VALID_STREAMS);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
}

const STREAM_OF_PLAIN_TYPE: &str = r"
import std/net/remote (Feed)
type Change = { id: i32 }
effect Notes {
  fn changes() -> Feed[Change]
  fn count() -> i32
} deriving (Remote)
";

// [PRG-24]
#[test]
fn the_values_of_a_stream_are_what_has_to_be_sent() {
    let found = report(STREAM_OF_PLAIN_TYPE);
    let wanted = "`Change` cannot be sent in an answer of `Notes`: it does not implement `Encode` \
                  and `Decode`";
    assert_eq!(found.matches("error[").count(), 1, "{found}");
    assert!(found.contains(wanted), "{found}");
}

// [PRG-24], [PRG-120]
#[test]
fn a_stream_as_a_result_is_answered_with_the_feed_to_write() {
    let source = STREAM_OF_PLAIN_TYPE
        .replace(
            "(Feed)",
            "(Api)\nimport std/async (Async)\nimport std/core/stream (Stream)",
        )
        .replace("Feed[Change]", "Stream[i32, Async]");
    let found = report(&source);
    assert_eq!(found.matches("error[").count(), 1, "{found}");
    assert!(
        found.contains("`Stream[i32, Async]` cannot be sent"),
        "{found}"
    );
    assert!(
        found.contains("has the result `Feed[T]` of `std/net/remote`"),
        "{found}"
    );
}

const READS: &str = r"
effect Notes {
  fn list(query: String) -> Array[String]
  fn add(title: String) -> i32
} deriving (Remote(list, lists, list, add_note))
";

// [PRG-21]
#[test]
fn a_name_in_remote_that_is_no_operation_or_is_there_twice_is_reported() {
    assert_snapshot!(report(READS));
}
