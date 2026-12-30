//! Programs that use packages in folders next to them.

use std::fs;

use crate::files::packages::helpers::{self, manifest};
use crate::files::run::run;
use crate::program;

const MAIN: &str = "import money
import money/rates
import numbers

fn main() -> Unit does Console {
  Console.print_line(\"${money.euros(2).cents + rates.standard() + numbers.one()}\")
}

test \"of the program\" { assert(money.euros(1).cents == 100) }
";

const MONEY: &str = "import numbers
import rates

pub type Money = { cents: i32 }

pub fn euros(count: i32) -> Money { Money { cents: numbers.hundred() * count * rates.one() } }

test \"of the dependency\" { assert(false) }
";

// [PKG-01], [PKG-05]
#[test]
fn a_program_uses_packages_in_folders_next_to_it() {
    let folder = helpers::folder_with(
        "packages_run",
        &[
            (
                "shop/asterion.toml",
                &manifest("shop", &["money", "numbers"]),
            ),
            ("shop/src/main.ast", MAIN),
            ("money/asterion.toml", &manifest("money", &["numbers"])),
            ("money/src/lib.ast", MONEY),
            (
                "money/src/rates.ast",
                "pub fn standard() -> i32 { 25 }\npub(pkg) fn one() -> i32 { 1 }\n",
            ),
            ("numbers/asterion.toml", &manifest("numbers", &[])),
            (
                "numbers/src/lib.ast",
                "pub fn one() -> i32 { 1 }\npub fn hundred() -> i32 { 100 }\n",
            ),
        ],
    );
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "226\n");
    assert_eq!(outcome.code, Some(0));
}

// [PKG-06]
#[test]
fn only_the_tests_of_the_package_itself_run() {
    let folder = helpers::folder_with(
        "packages_test",
        &[
            (
                "shop/asterion.toml",
                &manifest("shop", &["money", "numbers"]),
            ),
            ("shop/src/main.ast", MAIN),
            ("money/asterion.toml", &manifest("money", &["numbers"])),
            ("money/src/lib.ast", MONEY),
            (
                "money/src/rates.ast",
                "pub fn standard() -> i32 { 25 }\npub(pkg) fn one() -> i32 { 1 }\n",
            ),
            ("numbers/asterion.toml", &manifest("numbers", &[])),
            (
                "numbers/src/lib.ast",
                "pub fn one() -> i32 { 1 }\npub fn hundred() -> i32 { 100 }\n",
            ),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok main: of the program\n1 of 1 tests passed\n"
    );
}

// [PKG-01]
#[test]
fn a_dependency_has_to_be_a_package_with_that_name() {
    let main = ("shop/src/main.ast", "fn main() -> Unit {}\n");
    let missing = helpers::problem(
        "packages_missing",
        &[("shop/asterion.toml", &manifest("shop", &["money"])), main],
    );
    let expected = "error[PKG-01]: the dependency `money` is not a package: there is no \
                    `asterion.toml` in shop/../money\n --> shop/asterion.toml:";
    assert!(missing.starts_with(expected), "{missing}");
    let unnamed = helpers::problem(
        "packages_unnamed",
        &[
            ("shop/asterion.toml", &manifest("shop", &["money"])),
            main,
            ("money/src/lib.ast", ""),
        ],
    );
    assert_eq!(unnamed, missing);
    let renamed = helpers::problem(
        "packages_renamed",
        &[
            ("shop/asterion.toml", &manifest("shop", &["money"])),
            main,
            ("money/asterion.toml", &manifest("coins", &[])),
        ],
    );
    let expected = "error[PKG-01]: the dependency `money` is the package `coins`. A dependency \
                    has the name of its package\n --> shop/asterion.toml:";
    assert!(renamed.starts_with(expected), "{renamed}");
}

// [PKG-01]
#[test]
fn two_packages_cannot_have_one_name() {
    let errors = helpers::problem(
        "packages_same_name",
        &[
            (
                "shop/asterion.toml",
                "[package]\nname = \"shop\"\n[dependencies]\nmoney = { path = \"../money\" }\n\
                 numbers = { path = \"../numbers\" }\n",
            ),
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
            (
                "money/asterion.toml",
                "[package]\nname = \"money\"\n[dependencies]\nnumbers = { path = \"../other\" }\n",
            ),
            ("numbers/asterion.toml", &manifest("numbers", &[])),
            ("other/asterion.toml", &manifest("numbers", &[])),
        ],
    );
    assert_eq!(
        errors,
        "two packages are called `numbers`: shop/../money/../other and shop/../numbers\n"
    );
}

// [PKG-01]
#[test]
fn packages_cannot_depend_on_each_other_in_a_circle() {
    let main = ("shop/src/main.ast", "fn main() -> Unit {}\n");
    let circle = helpers::problem(
        "packages_circle",
        &[
            ("shop/asterion.toml", &manifest("shop", &["money"])),
            main,
            ("money/asterion.toml", &manifest("money", &["numbers"])),
            ("numbers/asterion.toml", &manifest("numbers", &["money"])),
        ],
    );
    assert_eq!(
        circle,
        "these packages depend on each other: money -> numbers -> money\n"
    );
    let itself = helpers::problem(
        "packages_itself",
        &[("shop/asterion.toml", &manifest("shop", &["shop"])), main],
    );
    assert_eq!(itself, "the package `shop` depends on itself\n");
}

// [PKG-01]
#[test]
fn a_mistake_in_the_file_of_a_package_is_reported() {
    let main = ("shop/src/main.ast", "fn main() -> Unit {}\n");
    let problem = |name: &str, manifest: &str| {
        helpers::problem(name, &[("shop/asterion.toml", manifest), main])
    };
    let key = "[package]\nname = \"shop\"\n\n[dev-dependencies]\nmoney = { path = \"../money\" }\n";
    let expected = "error[PKG-01]: `dev-dependencies` is not a key of `asterion.toml`
 --> shop/asterion.toml:4:2
  |
4 | [dev-dependencies]
  |  ^^^^^^^^^^^^^^^^
  |
  = note: did you mean `dev_dependencies`?
  = see: asterion doc PKG-01
";
    assert_eq!(problem("packages_key", key), expected);

    // Whoever adds a line at the end of a new file writes it under `[package]`.
    let below = "[package]\nname = \"shop\"\n\nmoney = { git = \"../money\", version = \"1\" }\n";
    let below = problem("packages_dependency_elsewhere", below);
    let expected =
        "error[PKG-01]: `money` is not a key of `[package]`\n --> shop/asterion.toml:4:1\n";
    assert!(below.starts_with(expected), "{below}");
    let note = "  = note: a dependency belongs under `[dependencies]`\n";
    assert!(below.contains(note), "{below}");

    let version = "[package]\nname = \"shop\"\n[dependencies]\njson = \"1.8\"\n";
    let version = problem("packages_version", version);
    let expected = "error[PKG-13]: a version needs the repository that has it: write `json = { git \
                    = \"...\", version = \"...\" }`\n --> shop/asterion.toml:4:1\n";
    assert!(version.starts_with(expected), "{version}");
    let syntax = problem("packages_syntax", "[package\nname = 1\n");
    let expected = "error[PKG-01]: this is not TOML: unclosed table, expected `]`\n --> \
                    shop/asterion.toml:1:9\n";
    assert!(syntax.starts_with(expected), "{syntax}");
}

// [PKG-33]
#[test]
fn a_package_for_another_asterion_is_refused_before_anything_else() {
    let shop = "[package]\nname = \"shop\"\n\n[dependencies]\nmoney = { path = \"../money\" }\n";
    let money = "[package]\nname = \"money\"\nasterion = \"999\"\n";
    let problem = helpers::problem(
        "packages_other_asterion",
        &[
            ("shop/asterion.toml", shop),
            (
                "shop/src/main.ast",
                "import money\n\nfn main() { money.new_syntax!() }\n",
            ),
            ("money/asterion.toml", money),
            ("money/src/lib.ast", "pub fn new_syntax!() {}\n"),
        ],
    );
    let expected = concat!(
        "error[PKG-33]: this package is for Asterion 999, and this is ",
        env!("CARGO_PKG_VERSION"),
        ": install that version, or change `asterion` when the package works with this one\n \
         --> shop/../money/asterion.toml:3:12\n"
    );
    assert!(problem.starts_with(expected), "{problem}");
    assert_eq!(problem.matches("error[").count(), 1, "{problem}");
}

// [MOD-03], [PKG-18]
#[test]
fn test_files_and_dependencies_for_tests_are_only_for_tests() {
    let toml = "[package]\nname = \"shop\"\n\n[dev_dependencies]\nfake_clock = { path = \"../fake_clock\" }\n";
    let main = "pub(pkg) fn inside() -> i32 { 1 }\n\n\
                fn main() -> Unit does Console { Console.print_line(\"runs\") }\n";
    let beside = "import main\nimport fake_clock\n\n\
                  test \"beside the code\" { assert(main.inside() + fake_clock.now() == 8) }\n";
    let apart = "import main\n\ntest \"in its own folder\" { assert(main.inside() == 1) }\n";
    let folder = helpers::folder_with(
        "packages_test_files",
        &[
            ("shop/asterion.toml", toml),
            ("shop/src/main.ast", main),
            ("shop/src/order_test.ast", beside),
            ("shop/tests/more.ast", apart),
            ("fake_clock/asterion.toml", &manifest("fake_clock", &[])),
            ("fake_clock/src/lib.ast", "pub fn now() -> i32 { 7 }\n"),
            // A test file of a dependency is not read, so its mistakes do not matter.
            ("fake_clock/src/broken_test.ast", "this is not code\n"),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok order_test: beside the code\nok tests/more: in its own folder\n2 of 2 tests passed\n"
    );
    // A normal build leaves the test files out, also when they have mistakes.
    fs::write(shop.join("src/order_test.ast"), "this is not code\n").unwrap();
    let outcome = run(&shop);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "runs\n");
}

// [PKG-06]
#[test]
fn an_import_of_a_dependency_of_a_dependency_says_which_line_to_add() {
    let main = "import money\nimport numbers\n\n\
                fn main() -> Unit { let _total = money.euros(1).cents + numbers.one() }\n";
    let problem = helpers::problem(
        "packages_indirect",
        &[
            ("shop/asterion.toml", &manifest("shop", &["money"])),
            ("shop/src/main.ast", main),
            ("money/asterion.toml", &manifest("money", &["numbers"])),
            (
                "money/src/lib.ast",
                "import numbers\npub type Money = { cents: i32 }\n\
                 pub fn euros(count: i32) -> Money { Money { cents: numbers.one() * count } }\n",
            ),
            ("numbers/asterion.toml", &manifest("numbers", &[])),
            ("numbers/src/lib.ast", "pub fn one() -> i32 { 100 }\n"),
        ],
    );
    assert!(
        problem.contains("error[PKG-06]: this package does not depend on `numbers`"),
        "{problem}"
    );
    assert!(
        problem.contains(
            "note: add the line `numbers = { path = \"../numbers\" }` under `[dependencies]` in \
             the `asterion.toml` of this package"
        ),
        "{problem}"
    );
}

// [MOD-08]
#[test]
fn an_import_of_an_unknown_first_part_says_what_the_first_part_names() {
    let shop = |import: &str| {
        let main = format!("import {import}\n\nfn main() -> Unit {{ }}\n");
        helpers::problem(
            "packages_first_part",
            &[
                ("shop/asterion.toml", &manifest("shop", &["money"])),
                ("shop/src/main.ast", &main),
                ("money/asterion.toml", &manifest("money", &[])),
                ("money/src/lib.ast", "pub fn one() -> i32 { 100 }\n"),
            ],
        )
    };
    let unknown = shop("ui/words");
    assert!(
        unknown.contains("error[MOD-08]: there is no module `ui/words`"),
        "{unknown}"
    );
    assert!(
        unknown.contains(
            "note: the first part of an import names a module of this package, a dependency \
             listed under `[dependencies]` in `asterion.toml`, or `std`"
        ),
        "{unknown}"
    );
    assert!(
        unknown.contains("note: this package depends on: money"),
        "{unknown}"
    );
    assert!(!unknown.contains("did you mean"), "{unknown}");
    // A first part with a small mistake is matched to the dependency.
    let close = shop("mony/rates");
    assert!(close.contains("note: did you mean `money`?"), "{close}");
    // Also if the library has a module with the same last word.
    let as_in_library = shop("mony/locks");
    assert!(
        as_in_library.contains("note: did you mean `money`?") && !as_in_library.contains("std/"),
        "{as_in_library}"
    );
    // The first part exists, so the rest is what is wrong, and the note would not help.
    let known = shop("money/rates");
    assert!(
        known.contains("error[MOD-08]: there is no module `money/rates`"),
        "{known}"
    );
    assert!(!known.contains("the first part of an import"), "{known}");
}

// [MOD-30]
#[test]
fn a_package_can_test_that_a_function_panics() {
    let lib = "pub fn at(items: Array[i32], position: usize) -> i32 { items[position] }\n\n\
               test \"in the module\" {\n  \
               assert(assert_panics { at([1], 3) }.contains(\"no element at position 3\"))\n}\n";
    let beside = "import std/testing (assert_panics)\nimport lib (at)\n\n\
                  test \"beside the code\" {\n  \
                  assert(assert_panics { at([1, 2], 2) }.contains(\"in an array with 2 elements\"))\n}\n";
    let folder = helpers::folder_with(
        "packages_panics",
        &[
            ("shop/asterion.toml", &manifest("shop", &[])),
            (
                "shop/src/lib.ast",
                &format!("import std/testing (assert_panics)\n{lib}"),
            ),
            ("shop/src/lib_test.ast", beside),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok lib: in the module\nok lib_test: beside the code\n2 of 2 tests passed\n"
    );
    // A program cannot catch a panic, so a normal build refuses the function.
    let main = "import std/testing (assert_panics)\n\nfn main() -> Unit {\n  \
                let _message = assert_panics { 1 }\n}\n";
    fs::write(shop.join("src/main.ast"), main).unwrap();
    let outcome = run(&shop);
    assert!(
        outcome.errors.contains(
            "error[MOD-30]: `assert_panics` can use the effect `Test`, but `main` cannot"
        ),
        "{}",
        outcome.errors
    );
}
