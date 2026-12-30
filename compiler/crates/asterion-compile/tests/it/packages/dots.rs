//! Where a dot looks: the module of the type, and then the traits that the file can name (EXP-39, MOD-45).

use crate::packages::programs::{compile, problems};
use crate::program;

/// A package with two types in the files of one index, and with functions for them in other files.
const CALENDAR: &str = "\
//! package: calendar
//! file: lib
pub import day (Day)
pub import hour (Hour, start_of)

pub fn after(day: Day, days: i32) -> Day { Day { number: day.number + days } }
//! file: day
pub(pkg) type Day = { number: i32 }

pub fn parse(text: String) -> Option[Day] { i32.parse(text).ok().map(fn(number) Day { number }) }
pub fn next(day: Day) -> Day { Day { number: day.number + 1 } }
pub(pkg) fn number(day: Day) -> i32 { day.number }
fn secret(day: Day) -> i32 { day.number }
//! file: hour
import day (Day)

pub(pkg) type Hour = { of: i32 } deriving (Eq)

pub fn parse(text: String) -> Option[Hour] { i32.parse(text).ok().map(fn(of) Hour { of }) }
pub(pkg) fn start_of(day: Day) -> Hour { Hour { of: day.number() * 24 } }
//! file: extra
import day (Day)

pub(pkg) fn before(day: Day) -> Day { Day { number: day.number - 1 } }
//! file: names
import day (Day)

pub trait Named { fn name(self) -> String }
impl Named for Day { fn name(self) -> String { \"day ${self.number}\" } }
";

/// The problems of a program that uses the package, each with its notes.
fn told(main: &str) -> Vec<String> {
    let compilation = compile(&format!(
        "//! package: shop -> calendar\n//! file: main\n{main}{CALENDAR}"
    ));
    let all = compilation.diagnostics.iter();
    let told = all.map(|diagnostic| {
        let report = diagnostic.report();
        let hints = report.hints().iter().map(|hint| &hint.message);
        let more = report.notes().iter().chain(hints);
        let more: Vec<_> = more.map(|text| format!("; {text}")).collect();
        format!("{}{}", report.message(), more.concat())
    });
    told.collect()
}

// [EXP-39], [EXP-40], [MOD-45]
#[test]
fn the_module_of_a_type_has_the_functions_of_its_file_and_what_the_index_adds() {
    let main = "\
import calendar (Day, Hour)
import calendar/names (Named)

pub fn f(day: Day) -> Option[Hour] {
  let named = day.name()
  let hour = Hour.parse(named)
  if hour == None { hour } else { Day.parse(named).map(fn(day) day.next().after(2).start_of()) }
}
";
    assert_eq!(told(main), [""; 0]);
}

// [EXP-39], [MOD-45]
#[test]
fn a_function_that_the_index_does_not_pass_on_is_found_by_nobody() {
    let main = "import calendar (Day)\n\nfn f(day: Day) -> Day { day.before() }\n";
    let looked = "there is no function `before` for the type `Day`; it has `after`, `next`, `parse`, \
                  `start_of`; a dot looks in `calendar`, the module of `Day`, and then in the traits that this file can name";
    assert_eq!(told(main), [looked]);
    // It is the same in the package itself, where it can be called without a dot.
    let inside = CALENDAR.replace("day.number + days } }", "day.before().number + days } }");
    let inside = inside.replace(
        "pub import day (Day)\n",
        "import extra\npub import day (Day)\n",
    );
    let problems = problems(&inside);
    assert_eq!(
        problems,
        ["calendar/lib.ast:5 error[EXP-39] there is no function `before` for the type `Day`"]
    );
}

// [EXP-39], [MOD-45]
#[test]
fn a_function_that_is_private_or_of_the_package_is_not_for_others() {
    for (name, wanted) in [
        ("secret", "`secret` is private to the module of `Day`"),
        (
            "number",
            "`number` can only be used inside of the package of `Day`",
        ),
    ] {
        let main = format!("import calendar (Day)\n\nfn f(day: Day) -> i32 {{ day.{name}() }}\n");
        let told = told(&main);
        assert_eq!(told.len(), 1, "{told:?}");
        assert!(told.concat().contains(wanted), "{told:?}");
    }
}

// [EXP-39]
#[test]
fn a_function_of_the_program_for_a_type_of_a_package_is_called_without_a_dot() {
    let main = "\
import calendar (Day)

fn twice(day: Day) -> Day { day.next().next() }

fn f(day: Day) -> Day { day.twice() }
fn g(day: Day) -> Day { day |> twice }
";
    let wanted = "there is no function `twice` for the type `Day`; only functions of the module of `Day` are \
                  called with a dot: write `twice(day)`; a dot looks in `calendar`, the module of `Day`, and \
                  then in the traits that this file can name";
    assert_eq!(told(main), [wanted]);
}

// [EXP-39], [EXP-64]
#[test]
fn a_new_function_for_something_else_changes_no_call() {
    let main = "import calendar (Day)\nimport calendar/names (Named)\n\n\
                pub fn f(day: Day) -> String { day.name() }\n";
    let with = |added: &str| {
        let calendar = CALENDAR.replace("pub fn after", &format!("{added}\npub fn after"));
        let text = format!("//! package: shop -> calendar\n//! file: main\n{main}{calendar}");
        program::problems(&compile(&text))
    };
    assert_eq!(with(""), [""; 0]);
    assert_eq!(
        with("pub fn name(hour: Hour) -> i32 { hour.of }\n"),
        [""; 0]
    );
    assert_eq!(
        with("pub fn name(number: i32) -> Day { Day { number } }\n"),
        [""; 0]
    );
    // One that belongs to the type is the one that is called, also with other arguments.
    let own = with("pub fn name(day: Day, by: i32) -> i32 { day.number + by }\n");
    assert!(own.concat().contains("main.ast:4 error"), "{own:?}");
}

// [EXP-39]
#[test]
fn a_function_of_a_trait_that_is_not_imported_names_the_import() {
    let told = told("import calendar (Day)\n\nfn f(day: Day) -> String { day.name() }\n");
    let told = told.concat();
    assert!(told.contains("import calendar/names (Named)"), "{told}");
    assert!(
        told.contains("a dot looks in `calendar`, the module of `Day`"),
        "{told}"
    );
}

// [MOD-45]
#[test]
fn an_index_has_no_second_function_for_a_type() {
    let twice = CALENDAR
        .replace("(Hour, start_of)", "(Hour, next, start_of)")
        .replace(
            "pub(pkg) fn start_of",
            "pub(pkg) fn next(day: Day) -> Day { day }\npub(pkg) fn start_of",
        );
    assert_eq!(
        problems(&twice),
        [
            "calendar/lib.ast:2 error[MOD-45] `lib` has a function `next` for `Day`, and the file of \
             `Day` has one too"
        ]
    );
    // One that takes or gives something else is no second one.
    let other = twice.replace(
        "pub(pkg) fn next(day: Day) -> Day { day }",
        "pub(pkg) fn next(text: String) -> String { text }",
    );
    assert_eq!(program::problems(&compile(&other)), [""; 0]);
}

// [TYP-105]
#[test]
fn only_the_library_declares_types_that_are_built_in() {
    let problems = problems(
        "//! package: shop\n//! file: main\nextern \"intrinsic\" { type Array[T] }\nfn main() -> Unit {}\n",
    );
    let problems = problems.join("\n");
    assert!(
        problems.contains(
            "error[TYP-105] only the standard library declares types in an `extern` block"
        ),
        "{problems}"
    );
}
