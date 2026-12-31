//! What a package passes on to others with `pub import` (MOD-33, MOD-34).

use asterion_compile::{PackageTarget, PackageTargets};

use crate::packages::programs::{compile, packages, problems};
use crate::program;

/// A package whose folder `yaml` is a module with an index.
const DATA: &str = "\
//! package: data
//! file: lib
pub import yaml (parse_all)
//! file: yaml/lib
/// Reading
pub import yaml/parser (parse, Document, Reader)
pub(pkg) import yaml/parser (parse_all)

/// Writing
pub import yaml/writer (to_yaml)
//! file: yaml/parser
import yaml/lines

pub(pkg) type Document = { lines: Array[String] }
pub(pkg) trait Reader { fn read(self) -> i32 }
impl Reader for Document { fn read(self) -> i32 { 1 } }
pub(pkg) fn parse(text: String) -> Document { Document { lines: lines.of(text) } }
pub(pkg) fn parse_all(text: String) -> Array[String] { [text] }
pub(pkg) fn inside(document: Document) -> i32 { document.read() }
//! file: yaml/lines
pub(pkg) fn of(text: String) -> Array[String] { text.split(\"\\n\") }
//! file: yaml/writer
import yaml/parser (Document)

pub(pkg) fn to_yaml(document: Document) -> String { document.lines.join(\"\\n\") }
";

fn shop(main: &str) -> String {
    format!("//! package: shop -> data\n//! file: main\n{main}{DATA}")
}

// [MOD-40]
#[test]
fn what_nobody_can_reach_in_a_part_has_a_warning() {
    let text = "\
//! package: calendar
//! file: lib
pub import day (Day, Clock)
//! file: day
pub(pkg) opaque type Day = i32
pub(pkg) effect Clock { fn now() -> i32 }
pub fn parse(text: String) -> Option[Day] { i32.parse(text).ok().map(fn(day) Day(day)) }
pub fn today() -> i32 does Clock { Clock.now() }
pub type Later[E] = fn() -> i32 does E
pub fn tomorrow(days: i32) -> Later[Clock] { fn() Clock.now() + days }
pub fn helper(day: i32) -> i32 { day }
pub type Lost = { day: i32 }
//! file: route
pub fn go() -> i32 { 1 }
";
    let compilation = compile(text);
    let note = "which does not export";
    let found = compilation.diagnostics.iter().map(|found| {
        let report = found.report();
        assert!(report.notes().iter().any(|text| text.contains(note)));
        report.message().to_owned()
    });
    let found: Vec<_> = found.collect();
    assert_eq!(
        found,
        [
            "`today` is `pub`, but no other package can use it",
            "`Later` is `pub`, but no other package can use it",
            "`tomorrow` is `pub`, but no other package can use it",
            "`helper` is `pub`, but no other package can use it",
            "`Lost` is `pub`, but no other package can use it",
        ]
    );
}

// [MOD-40], [EXP-39]
#[test]
fn a_function_beside_a_trait_is_none_of_the_trait() {
    let text = "\
//! package: shapes
//! file: lib
pub import shape (Shape)
//! file: shape
pub(pkg) trait Shape {
  fn area(local self) -> i32
  fn sized(area: i32) -> Self
}
pub trait Hidden { fn hide(local self) -> i32 }
pub fn doubled[S: Shape](shape: local S) -> i32 { shape.area() * 2 }
pub fn unit[S: Shape]() -> S { S.sized(1) }
pub fn count[S: Shape](more: i32, shape: S) -> i32 { shape.area() + more }
pub fn hidden[H: Hidden](value: H) -> i32 { value.hide() }
";
    let compilation = compile(text);
    let found = compilation.diagnostics.iter();
    let found: Vec<_> = found.map(|found| found.report().message()).collect();
    assert_eq!(
        found,
        [
            "`Hidden` is `pub`, but no other package can use it",
            "`doubled` is `pub`, but no other package can use it",
            "`unit` is `pub`, but no other package can use it",
            "`count` is `pub`, but no other package can use it",
            "`hidden` is `pub`, but no other package can use it",
        ]
    );
}

// [MOD-33], [MOD-34], [EXP-39], [EXP-40], [PKG-06]
#[test]
fn another_package_uses_what_an_index_passes_on() {
    let text = shop(
        "\
import data
import data/yaml (Document, Reader)

fn main() -> Unit {
  let document: Document = yaml.parse(\"a\")
  assert(document.to_yaml() == yaml.to_yaml(Document.parse(\"a\")))
  assert(document.read() == Reader.read(document) && data.parse_all(\"b\") == [\"b\"])
}
",
    );
    let compilation = compile(&text);
    assert_eq!(program::problems(&compilation), [""; 0]);
    assert!(compilation.program.is_some());
}

// [MOD-34], [PKG-06], [MOD-31]
#[test]
fn another_package_does_not_import_the_parts_of_a_folder() {
    let text = shop(
        "\
import data/yaml/lines
import data/yaml/parser (parse)
import data/yaml/writer as out
import data/yaml/parsr

fn main() -> Unit {
  let _ = parse(\"a\").to_yaml()
  let _ = lines.of(\"a\").len() + out.to_yaml(parse(\"a\")).byte_len()
}
",
    );
    assert_eq!(
        problems(&text),
        [
            "shop/main.ast:1 error[MOD-34] `data/yaml/lines` has nothing for other packages",
            "shop/main.ast:2 error[MOD-34] `data/yaml/parser` has nothing for other packages",
            "shop/main.ast:3 error[MOD-34] `data/yaml/writer` has nothing for other packages",
            "shop/main.ast:4 error[MOD-08] there is no module `data/yaml/parsr`",
        ]
    );
    let compilation = compile(&text);
    let written = compilation.diagnostics.iter().map(|diagnostic| {
        let hints = diagnostic.report().hints().iter();
        let hints: Vec<_> = hints.map(|hint| &*hint.message).collect();
        hints.join(", ")
    });
    assert_eq!(
        written.collect::<Vec<_>>(),
        [
            "",
            "import it from `data/yaml`: write `import data/yaml (parse)`",
            "import it from `data/yaml`: write `import data/yaml as out`",
            "",
        ]
    );
}

// [MOD-34], [EXP-39]
#[test]
fn messages_to_other_packages_name_the_index() {
    let text = shop(
        "\
import data/yaml
import data/yaml (inside) as other

fn first() -> i32 { yaml.parse(\"a\").inside() }
fn second() -> Unit { let _ = to_yaml(yaml.parse(\"a\")) }
fn third() -> i32 { yaml.parse(\"a\").parse_all() }
fn main() -> Unit { let _ = first() + third(); second() }
",
    );
    assert_eq!(
        problems(&text),
        [
            "shop/main.ast:2 error[MOD-08] the module `data/yaml` has nothing called `inside`",
            "shop/main.ast:4 error[EXP-39] `inside` can be used only in the package that declares \
             `Document`",
            "shop/main.ast:5 error[MOD-24] there is no function called `to_yaml` here",
            "shop/main.ast:6 error[EXP-39] `parse_all` can be used only in the package that \
             declares `Document`",
        ]
    );
    let compilation = compile(&text);
    let text = format!("{:?}", compilation.diagnostics);
    assert!(
        text.contains("`to_yaml` is in `data/yaml`: write `import data/yaml (to_yaml)`"),
        "{text}"
    );
    assert!(!text.contains("yaml/parser"), "{text}");
}

// [MOD-33], [MOD-34]
#[test]
fn only_what_a_package_has_for_itself_is_passed_on() {
    let text = "\
//! package: shop -> data
//! file: main
pub import data/yaml (Document)
pub import std/core/list (List, first)
pub import order (Order)

fn main() -> Unit {}
//! file: order
pub type Order = { id: i32 }
";
    let text = format!("{text}{DATA}");
    assert_eq!(
        problems(&text),
        [
            "shop/main.ast:1 error[MOD-34] `Document` is from another package, so it cannot be \
             exported here with `pub import`",
            "shop/main.ast:2 error[MOD-34] `List` is from another package, so it cannot be \
             exported here with `pub import`",
            "shop/main.ast:2 error[MOD-34] `first` is from another package, so it cannot be \
             exported here with `pub import`",
            "shop/main.ast:3 error[MOD-34] `Order` is already exported from `order`, so leave it \
             out here",
        ]
    );
}

// [MOD-12], [MOD-33]
#[test]
fn an_index_passes_on_the_types_that_its_functions_need() {
    let text = "\
//! package: data
//! file: yaml/lib
pub import yaml/parser (parse, Holder)
//! file: yaml/parser
pub(pkg) type Json = | Null
pub(pkg) type Holder = { json: Json }
pub(pkg) fn parse() -> Json { Null }
pub(pkg) fn inside() -> Json { Null }
";
    let compilation = compile(text);
    assert_eq!(
        program::problems(&compilation),
        [
            "data/yaml/parser.ast:2 error[MOD-12] everyone can use this declaration, but not the \
             `Json` in it",
            "data/yaml/parser.ast:3 error[MOD-12] everyone can use this declaration, but not the \
             `Json` in it",
        ]
    );
    let first = compilation.diagnostics.first().unwrap().report();
    assert_eq!(
        first.notes(),
        ["`yaml` exports `Holder` with `pub import`: add `Json` there as well"]
    );
    // A function of another module can be for everyone if it only needs what the index passes on.
    let right = "\
//! package: data
//! file: yaml/lib
pub import yaml/parser (Json)
//! file: yaml/parser
pub(pkg) type Json = | Null
//! file: yaml/tools
import yaml/parser (Json)
pub fn nothing() -> Json { Null }
";
    assert_eq!(program::problems(&compile(right)), [""; 0]);
}

// [MOD-01]
#[test]
fn two_files_for_one_module_are_an_error_that_names_both() {
    let text = "\
//! package: shop
//! file: main
import yaml
fn main() -> Unit { yaml.one() }
//! file: yaml
pub fn one() -> Unit {}
//! file: yaml/lib
pub fn two() -> Unit {}
";
    assert_eq!(
        problems(text),
        [
            "shop/yaml/lib.ast:1 error[MOD-01] `yaml.ast` and `yaml/lib.ast` are both the module `yaml`"
        ]
    );
}

// [MOD-03], [MOD-33]
#[test]
fn a_folder_for_tests_can_have_an_index() {
    let text = "\
//! package: shop
//! file: main
fn main() -> Unit {}
//! file: tests/shared/lib
pub(pkg) import tests/shared/orders (order)
//! file: tests/shared/orders
pub(pkg) fn order() -> i32 { 1 }
//! file: tests/orders
import tests/shared
test \"an order\" { assert(shared.order() == 1) }
//! file: kept_test/lib
pub fn one() -> i32 { 1 }
//! file: other_test
import kept_test
test \"one\" { assert(kept_test.one() == 1) }
";
    assert_eq!(program::problems(&compile(text)), [""; 0]);
    let wrong = format!(
        "{text}//! file: user\nimport kept_test\npub fn f() -> i32 {{ kept_test.one() }}\n"
    );
    assert_eq!(
        problems(&wrong),
        [
            "shop/user.ast:1 error[MOD-03] `kept_test` is a test file, and only test files can import it"
        ]
    );
}

// [PKG-03], [MOD-33]
#[test]
fn an_index_for_both_targets_passes_on_nothing_that_only_the_browser_has() {
    let text = "\
//! package: ui
//! file: lib
pub import page (title)
pub import screen (draw)
//! file: page
pub(pkg) fn title() -> String { \"\" }
//! file: screen/lib
pub(pkg) import screen/parts (draw)
//! file: screen/parts
import std/foreign (IO)
extern \"js\" from \"./a.js\" { pub(pkg) fn draw() -> Unit does IO }
";
    let mut packages = packages(text);
    packages[0].targets = PackageTargets {
        targets: PackageTarget::ALL.to_vec(),
        browser_modules: vec!["screen".to_owned()],
    };
    let compilation = program::compile_packages(packages);
    assert_eq!(
        program::problems(&compilation),
        [
            "ui/lib.ast:2 error[PKG-03] `screen` works only in the browser, and this module is for native programs and the browser"
        ]
    );
}

// [PRG-20], [EXP-40], [MOD-33]
#[test]
fn an_effect_with_remote_is_passed_on_with_what_was_written_for_it() {
    let text = "\
//! package: page -> notes
//! file: main
import notes (Notes)
import std/net/http (Http, HttpError)

fn count() -> i32 does Http, Fail[HttpError] {
  Notes.through(\"http://localhost\") { Notes.count() + notes.twice() }
}
fn main() -> Unit { let _ = count }
//! package: notes
//! file: lib
pub import board/notes (Notes, twice)
//! file: board/notes
import std/net/remote (Api)

pub(pkg) effect Notes { fn count() -> i32 } deriving (Remote)
pub(pkg) fn api() -> Api { Api { path: \"/api\", version: \"1\" } }
pub(pkg) fn twice() -> i32 does Notes { Notes.count() * 2 }
";
    let problems = program::problems(&compile(text));
    let about_names = problems.iter().filter(|problem| {
        problem.contains("MOD-") || problem.contains("EXP-40") || problem.contains("PRG-20")
    });
    assert_eq!(about_names.count(), 0, "{problems:#?}");
}
