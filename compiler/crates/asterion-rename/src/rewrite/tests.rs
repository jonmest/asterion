//! Programs before and after names changed.

use std::collections::BTreeSet;

use asterion_compile::{Library, Origin, PackageTarget, Source, library};
use asterion_diag::Severity;
use asterion_span::SourceFiles;

use crate::new_library::NewLibrary;
use crate::rewrite::{Renaming, Trees, changes};
use crate::sources;
use crate::table::Table;

/// A module that is only in the library of these tests.
const OLD: &[(&str, &str)] = &[
    (
        "std/sky",
        "/// The sky.\n\
         pub type Star = { name: String, size: i32 } deriving (Eq, Debug)\n\
         pub type Kind = | Small | Large(i32)\n\
         pub effect Sky {\n  fn look() -> Star\n  fn wait_long() -> Unit\n}\n\
         pub fn star(name: String) -> Star { Star { name, size: 1 } }\n\
         pub fn grown(star: Star, by: i32 = 1) -> Star { { star with size: star.size + by } }\n\
         pub fn sum(numbers: Array[i32]) -> i32 { numbers.fold(0, fn(a, b) a + b) }\n\
         pub fn dark() -> Bool { true }\n",
    ),
    (
        "std/moon",
        "pub fn phase(day: i32) -> i32 { day % 28 }\npub fn is_full(day: i32) -> Bool { day == 14 }\n",
    ),
    (
        "std/sea",
        "pub fn depth() -> i32 { 1 }\npub fn width() -> i32 { 2 }\n",
    ),
];

const NEW: &[(&str, &str)] = &[
    (
        "std/net/space/lib",
        "pub import std/net/space/inner/star with Star, Kind\npub import std/net/space/inner/look with Night, total\n",
    ),
    (
        "std/net/space/inner/star",
        "pub(pkg) type Star = { title: String, size: i32 }\npub(pkg) type Kind = | Tiny | Large(i32)\n\
         pub fn named(name: String) -> Star { Star { title: name, size: 1 } }\n\
         pub fn grown(star: Star, more: i32 = 1) -> Star { star }\n",
    ),
    (
        "std/net/space/inner/look",
        "pub(pkg) effect Night {\n  fn look() -> i32\n}\npub(pkg) fn total(numbers: Array[i32]) -> i32 { 1 }\n",
    ),
    (
        "std/time/moon",
        "pub fn phase(day: i32) -> i32 { 1 }\npub fn is_full(day: i32) -> Bool { true }\n",
    ),
    ("std/sea", "pub fn width() -> i32 { 2 }\n"),
];

const TABLE: &str = "\
std/sky.{Star Kind grown} -> std/net/space.*
std/sky.star -> std/net/space.named
std/sky.sum -> std/net/space.total
std/sky.dark -> -   # an `if` is enough
std/sky.Sky -> std/net/space.Night
std/sky.Star.name -> std/net/space.Star.title
std/sky.Kind.Small -> std/net/space.Kind.Tiny
std/sky.Sky.wait_long !> std/async.Async.sleep   # say how long
std/moon.* -> std/time/moon.*
std/sea.depth -> std/time/moon.depth
label std/sky.grown by: -> more:
";

fn source(module: &str, text: &str) -> Source {
    Source {
        path: format!("{module}.ast"),
        module: module.to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    }
}

/// The program after the change, and what a person has to look at.
fn renamed(text: &str) -> (String, Vec<String>) {
    let own = OLD.iter().map(|(module, text)| source(module, text));
    let all = library().map(|(module, text)| source(module, text));
    let old = Library::of(all.chain(own).collect());
    let new = NEW.iter().map(|(module, text)| source(module, text));
    let new = NewLibrary::read(&new.collect::<Vec<_>>());
    let table = Table::parse(TABLE, &BTreeSet::new()).unwrap();
    let renaming = Renaming {
        old: &old,
        table: &table,
        new: &new,
        trees: &Trees::default(),
    };
    let compilation = asterion_compile::analyze(
        &old,
        vec![sources::of_sources(
            vec![source("main", text)],
            &[PackageTarget::Native],
        )],
    );
    let errors = compilation.diagnostics.iter();
    let errors = errors.filter(|found| found.severity() == Severity::Error);
    let errors: Vec<_> = errors.map(|found| found.report().message()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut files = compilation.files.iter();
    let (id, _) = files.find(|(id, _)| !compilation.is_library(*id)).unwrap();
    let mut found = changes(renaming, &compilation, id);
    let new = found.applied(text);
    let notes = found.notes.into_iter().map(|note| note.text);
    (new, notes.collect())
}

// [MOD-42]
#[test]
fn types_fields_variants_functions_and_labels_change() {
    let (text, notes) = renamed(
        "import std/sky with Kind, Star, star\n\n\
         fn size(kind: Kind) -> i32 {\n  match kind {\n    Small => 1\n    Kind.Large(size) => size\n  }\n}\n\n\
         fn main() -> Unit {\n  let first = star(\"Vega\")\n\
         \x20 let Star { name, size: _ } = first.grown(by: 2)\n  let other = sky.star(\"Rigel\")\n\
         \x20 print_line(\"${name} ${other.name} ${size(Small)}\")\n  print_line(sky.sum([1, 2]))\n\
         \x20 print_line(Star.grown(other).name)\n}\n",
    );
    assert_eq!(
        text,
        "import std/net/space with Kind, Star\n\n\
         fn size(kind: Kind) -> i32 {\n  match kind {\n    Tiny => 1\n    Kind.Large(size) => size\n  }\n}\n\n\
         fn main() -> Unit {\n  let first = Star.named(\"Vega\")\n\
         \x20 let Star { title: name, size: _ } = first.grown(more: 2)\n  let other = Star.named(\"Rigel\")\n\
         \x20 print_line(\"${name} ${other.title} ${size(Tiny)}\")\n  print_line(space.total([1, 2]))\n\
         \x20 print_line(Star.grown(other).title)\n}\n"
    );
    assert_eq!(notes, Vec::<String>::new());
}

// [MOD-42]
#[test]
fn effects_and_their_handlers_change_and_a_person_gets_the_rest() {
    let (text, notes) = renamed(
        "import std/sky with Sky\n\n\
         fn first() -> i32 does Sky { Sky.look().size }\n\n\
         fn main() -> Unit {\n  let size = handle first() {\n\
         \x20   Sky.look() => resume(sky.star(\"Vega\"))\n    Sky.wait_long() => resume(())\n  }\n\
         \x20 if sky.dark() { print_line(size) }\n}\n",
    );
    assert_eq!(
        text,
        "import std/async with Async\nimport std/net/space with Night, Star\nimport std/sky\n\n\
         fn first() -> i32 does Night { Night.look().size }\n\n\
         fn main() -> Unit {\n  let size = handle first() {\n\
         \x20   Night.look() => resume(Star.named(\"Vega\"))\n    Async.sleep() => resume(())\n  }\n\
         \x20 if sky.dark() { print_line(size) }\n}\n"
    );
    assert_eq!(
        notes,
        [
            "std/sky.Sky.wait_long: say how long",
            "std/sky.dark: an `if` is enough"
        ]
    );
}

// [MOD-42]
#[test]
fn a_variable_with_the_name_of_a_module_is_not_a_module() {
    let (text, notes) = renamed(
        "import std/moon\nimport std/console with Console\n\n\
         type Calendar = { phase: i32 }\n\n\
         fn main() -> Unit does Console {\n  let phase = moon.phase(30)\n\
         \x20 let sky = Calendar { phase }\n  print_line(sky.phase)\n  print_line(moon.is_full(phase))\n}\n",
    );
    assert_eq!(
        text,
        "import std/time/moon\nimport std/console with Console\n\n\
         type Calendar = { phase: i32 }\n\n\
         fn main() -> Unit does Console {\n  let phase = moon.phase(30)\n\
         \x20 let sky = Calendar { phase }\n  print_line(sky.phase)\n  print_line(moon.is_full(phase))\n}\n"
    );
    assert_eq!(notes, Vec::<String>::new());
}

// [MOD-42]
#[test]
fn a_field_that_keeps_its_name_stays_short() {
    let (text, notes) = renamed(
        "import std/sky with Star\n\n\
         pub fn made(name: String, size: i32) -> Star { Star { name, size } }\n",
    );
    assert_eq!(
        text,
        "import std/net/space with Star\n\n\
         pub fn made(name: String, size: i32) -> Star { Star { title: name, size } }\n"
    );
    assert_eq!(notes, [""; 0]);
}

// [MOD-42]
#[test]
fn a_module_keeps_the_name_that_its_import_gives_it() {
    let (text, notes) = renamed(
        "import std/moon as m\nimport std/sky as above with Star\n\n\
         fn size(star: Star) -> i32 { star.size + m.phase(3) }\n\n\
         fn main() -> Unit {\n  print_line(size(above.star(\"Vega\")) + above.sum([1]))\n}\n",
    );
    // `named` is written with its type, because the index does not pass it on.
    assert_eq!(
        text,
        "import std/net/space as above with Star\nimport std/time/moon as m\n\n\
         fn size(star: Star) -> i32 { star.size + m.phase(3) }\n\n\
         fn main() -> Unit {\n  print_line(size(Star.named(\"Vega\")) + above.total([1]))\n}\n"
    );
    assert_eq!(notes, Vec::<String>::new());
    let (text, notes) = renamed(
        "import std/sky as above with Star\n\n\
         fn is_day(_star: Star) -> Bool { !above.dark() }\n\n\
         fn main() -> Unit { let _ = is_day }\n",
    );
    assert_eq!(
        text,
        "import std/net/space with Star\nimport std/sky as above\n\n\
         fn is_day(_star: Star) -> Bool { !above.dark() }\n\n\
         fn main() -> Unit { let _ = is_day }\n"
    );
    assert_eq!(notes, ["std/sky.dark: an `if` is enough"]);
}

// [MOD-42]
#[test]
fn a_declaration_with_the_name_of_a_new_module_is_for_a_person() {
    let (text, notes) = renamed(
        "import std/sky with Star\n\nfn space(star: Star) -> i32 { star.size }\n\n\
         fn main() -> Unit { print_line(space(sky.star(\"Vega\"))) }\n",
    );
    assert_eq!(
        text,
        "import std/net/space with Star\n\nfn space(star: Star) -> i32 { star.size }\n\n\
         fn main() -> Unit { print_line(space(Star.named(\"Vega\"))) }\n"
    );
    assert_eq!(notes, ["an import has the name `space` as well"]);
}

// [MOD-42]
#[test]
fn an_import_of_a_module_that_is_still_there_stays() {
    let program = "import std/sea\n\nfn main() -> Unit { let _ = 1 }\n";
    let (text, notes) = renamed(program);
    assert_eq!(text, program);
    assert_eq!(notes, Vec::<String>::new());
}

// [MOD-42]
#[test]
fn two_files_with_one_path_are_two() {
    let trees = Trees::default();
    let read = |text: &str| {
        let mut files = SourceFiles::default();
        let file = files.add("std/sky.ast", text);
        trees.of(&files[file]).text().to_string()
    };
    assert_eq!(read("fn one() {}"), "fn one() {}");
    assert_eq!(read("fn another() {}"), "fn another() {}");
}
