//! Folders of the standard library: a module that is an index of files, types whose functions are in
//! a file of their own, and what programs import and call (MOD-40, MOD-41, MOD-42).

use asterion_compile::{Compilation, Library, Origin, Source};

use crate::program;

/// A folder below another one, as `std/time` will be, whose index passes on types, and next to it a
/// module of its own.
const FILES: [(&str, &str, &str); 5] = [
    (
        "std/sky/calendar",
        "lib",
        "/// Days.\n\n/// Days\npub import std/sky/calendar/day with Day, DayError, today\n\
         pub import std/sky/calendar/week with FirstDay\n",
    ),
    (
        "std/sky/calendar/day",
        "",
        "pub(pkg) opaque type Day = i32 deriving (Eq, Debug)\n\
         pub(pkg) type DayError = | NoDay deriving (Eq, Debug)\n\
         pub(pkg) fn today() -> Day { Day(7) }\n\
         pub fn parse(text: String) -> Day does Fail[DayError] {\n  \
         Day(i32.parse(text).ok_or(DayError.NoDay)?)\n}\n\
         pub fn next(day: Day) -> Day { let Day(number) = day\n  Day(number + 1) }\n",
    ),
    (
        "std/sky/calendar/week",
        "",
        "pub(pkg) type FirstDay = | Monday | Sunday deriving (Eq, Debug)\n\
         pub fn parse(text: String) -> Option[FirstDay] {\n  \
         if text == \"Monday\" { Some(Monday) } else { None }\n}\n",
    ),
    // The functions of a type in a module of their own, in the folder of the type.
    (
        "std/sky/calendar/first_day",
        "",
        "import std/sky/calendar/week with FirstDay\n\n\
         pub fn is_early(first: FirstDay) -> Bool { first == FirstDay.Monday }\n",
    ),
    (
        "std/sky/moon",
        "",
        "pub fn phase(day: i32) -> i32 { day % 28 }\n",
    ),
];

/// The library with these files.
fn library() -> Library {
    let all = asterion_compile::library();
    let sources = all.map(|(name, text)| (name, "", text));
    let sources = sources.chain(FILES).map(|(name, file, text)| Source {
        path: if file.is_empty() {
            format!("{name}.ast")
        } else {
            format!("{name}/{file}.ast")
        },
        module: name.to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    });
    Library::of(sources.collect())
}

fn compile(text: &str) -> Compilation {
    let source = Source {
        path: "main.ast".to_owned(),
        module: "main".to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    };
    asterion_compile::compile(&library(), [source])
}

/// The messages about a program, each with its notes and hints.
fn said(text: &str) -> Vec<String> {
    let compilation = compile(text);
    let all = compilation.diagnostics.iter().map(|diagnostic| {
        let report = diagnostic.report();
        let hints = report.hints().iter().map(|hint| &hint.message);
        let more = report.notes().iter().chain(hints);
        let more: Vec<_> = more.map(|text| format!("\n  {text}")).collect();
        format!("{}{}", report.message(), more.concat())
    });
    all.collect()
}

// [MOD-40], [MOD-41], [EXP-39], [EXP-40]
#[test]
fn types_of_an_index_bring_their_functions_from_their_own_files() {
    let compilation = compile(
        "\
import std/sky/calendar with Day, DayError, FirstDay
import std/sky/moon

test \"two types of one index have a function with the same name\" {
  assert(Day.parse(\"6\")?.next() == calendar.today())
  assert(Day.parse(\"x\") == Err(DayError.NoDay))
  assert(FirstDay.parse(\"Monday\").map(fn(day) day.is_early()) == Some(true))
  assert(moon.phase(30) == 2)
}
",
    );
    assert_eq!(program::problems(&compilation), [""; 0]);
}

// [MOD-40]
#[test]
fn a_part_of_an_index_cannot_be_imported_from_outside() {
    let found = said(
        "import std/sky/calendar/day with Day, next\n\nfn f(day: Day) -> Day { day.next() }\n",
    );
    assert_eq!(
        found,
        [
            "`std/sky/calendar/day` is a part of `std/sky/calendar`, and only its own package can import it\n  \
          `next` needs no import: it is called on a value, as in `value.next(...)`, or on its type, \
          as in `Type.next(...)`\n  write `import std/sky/calendar with Day`"
        ]
    );
}

// [MOD-40]
#[test]
fn a_function_of_a_type_is_not_one_of_the_index() {
    let found = said(
        "import std/sky/calendar\n\n\
         fn f() -> Unit { let _ = calendar.next(calendar.today()) }\n",
    );
    assert_eq!(
        found,
        ["`calendar` does not declare `next`\n  \
          `next` needs no import: it is called on a value, as in `value.next(...)`, or on its type, \
          as in `Type.next(...)`"]
    );
}

// [MOD-42]
#[test]
fn a_wrong_folder_is_answered_with_the_right_one() {
    let found = said(
        "import std/calendar with Day\nimport std/time/moon\n\nfn f(day: Day) -> i32 { let _ = day\n  moon.phase(1) }\n",
    );
    assert_eq!(
        found,
        [
            "there is no module `std/calendar`\n  the module is `std/sky/calendar`: write `import std/sky/calendar with Day`",
            "there is no module `std/time/moon`\n  the module is `std/sky/moon`: write `import std/sky/moon`",
        ]
    );
}

// [MOD-42]
#[test]
fn what_needs_no_import_any_more_says_how_it_is_called() {
    let found = said(
        "import std/range with reverse\nimport std/ordering\n\nfn f() -> Range[i32] { (0..3).reverse() }\n",
    );
    assert_eq!(
        found,
        [
            "there is no module `std/range`\n  `reverse` needs no import: it is called on a value, as in `value.reverse(...)`, or on its type, as in `Type.reverse(...)`",
            "there is no module `std/ordering`\n  what it had needs no import now: leave the import out",
        ]
    );
}
