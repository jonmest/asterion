//! Programs that consist of several packages.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::files::folder;
use crate::files::run::run;
use crate::program;

/// Creates the folder `name` with `files` in it: the path of each, and its content.
fn folder_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = folder::empty(name);
    for (path, content) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    folder
}

/// An `asterion.toml` with a name and dependencies in folders next to the package.
fn manifest(name: &str, dependencies: &[&str]) -> String {
    let lines = dependencies
        .iter()
        .map(|dependency| format!("{dependency} = {{ path = \"../{dependency}\" }}\n"));
    let lines: String = lines.collect();
    format!("[package]\nname = \"{name}\"\n\n[dependencies]\n{lines}")
}

/// What `asterion run` says about packages that cannot be used.
fn problem(name: &str, files: &[(&str, &str)]) -> String {
    let folder = folder_with(name, files);
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.code, Some(1), "{}", outcome.errors);
    assert_eq!(outcome.output, "");
    let folder = format!("{}/", folder.display());
    outcome.errors.replace(&folder, "")
}

const MAIN: &str = "import money
import money/rates
import numbers
import std/console with Console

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
    let folder = folder_with(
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
    let folder = folder_with(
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
    let missing = problem(
        "packages_missing",
        &[("shop/asterion.toml", &manifest("shop", &["money"])), main],
    );
    assert_eq!(
        missing,
        "shop/asterion.toml: the dependency `money` is not a package: there is no \
         `asterion.toml` in shop/../money\n"
    );
    let unnamed = problem(
        "packages_unnamed",
        &[
            ("shop/asterion.toml", &manifest("shop", &["money"])),
            main,
            ("money/src/lib.ast", ""),
        ],
    );
    assert_eq!(unnamed, missing);
    let renamed = problem(
        "packages_renamed",
        &[
            ("shop/asterion.toml", &manifest("shop", &["money"])),
            main,
            ("money/asterion.toml", &manifest("coins", &[])),
        ],
    );
    assert_eq!(
        renamed,
        "shop/asterion.toml: the dependency `money` is the package `coins`. A dependency has \
         the name of its package\n"
    );
}

// [PKG-01]
#[test]
fn two_packages_cannot_have_one_name() {
    let errors = problem(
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
    let circle = problem(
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
    let itself = problem(
        "packages_itself",
        &[("shop/asterion.toml", &manifest("shop", &["shop"])), main],
    );
    assert_eq!(itself, "the package `shop` depends on itself\n");
}

// [PKG-01]
#[test]
fn a_mistake_in_the_file_of_a_package_is_reported() {
    let main = ("shop/src/main.ast", "fn main() -> Unit {}\n");
    let layers = problem(
        "packages_layers",
        &[
            (
                "shop/asterion.toml",
                "[package]\nname = \"shop\"\n[layers]\n",
            ),
            main,
        ],
    );
    assert_eq!(
        layers,
        "shop/asterion.toml: `layers` is not supported yet\n"
    );
    let version = problem(
        "packages_version",
        &[
            (
                "shop/asterion.toml",
                "[package]\nname = \"shop\"\n[dependencies]\njson = \"1.8\"\n",
            ),
            main,
        ],
    );
    assert_eq!(
        version,
        "shop/asterion.toml: versions are not supported yet: write `json = { path = \"...\" }`\n"
    );
    let syntax = problem(
        "packages_syntax",
        &[("shop/asterion.toml", "[package\nname = 1\n"), main],
    );
    assert!(
        syntax.starts_with("shop/asterion.toml: TOML parse error at line 1"),
        "{syntax}"
    );
}

/// A program and a dependency `ui`, which both call JavaScript in a file called `page.js`.
fn with_foreign_code(name: &str) -> PathBuf {
    let main = "import std/foreign with IO
import ui

extern \"js\" from \"./page.js\" { fn own() -> String does IO }

fn main() -> Unit does IO { ui.show(own()) }
";
    let ui = "import std/foreign with IO

extern \"js\" from \"./parts/page.js\" { fn draw(text: String) -> Unit does IO }

pub fn show(text: String) -> Unit does IO { draw(text) }
";
    let trusting = format!(
        "{}\n[trust]\nforeign = [\"ui\"]\n",
        manifest("shop", &["ui"])
    );
    folder_with(
        name,
        &[
            ("shop/asterion.toml", &trusting),
            ("shop/src/main.ast", main),
            (
                "shop/src/page.js",
                "export const own = () => \"from the shop\";\n",
            ),
            ("ui/asterion.toml", &manifest("ui", &[])),
            ("ui/src/lib.ast", ui),
            (
                "ui/src/parts/page.js",
                "export const draw = (text) => console.log(\"ui:\", text);\n",
            ),
        ],
    )
}

// [PKG-05], [FFI-01]
#[test]
fn a_dependency_calls_its_own_foreign_code() {
    let folder = with_foreign_code("packages_foreign");
    let shop = folder.join("shop");
    let outcome = run(&shop);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "ui: from the shop\n");
    fs::remove_file(folder.join("ui/src/parts/page.js")).unwrap();
    let missing = run(&shop).errors.replace(folder.to_str().unwrap(), "");
    assert!(
        missing.starts_with("/shop/../ui/src/parts/page.js: ")
            && missing.ends_with("The function `draw` should be in it\n"),
        "{missing}"
    );
}

// [PKG-05], [FFI-01]
#[test]
fn a_built_program_has_the_foreign_code_of_its_dependencies() {
    let folder = with_foreign_code("packages_build");
    let shop = folder.join("shop");
    let built = program::asterion(&["build", shop.to_str().unwrap()]);
    assert!(built.status.success());
    let moved = folder::empty("packages_build_moved").join("dist");
    fs::rename(shop.join("dist"), &moved).unwrap();
    fs::remove_dir_all(folder).unwrap();
    assert!(moved.join("foreign/page.js").is_file());
    assert!(moved.join("foreign-ui/parts/page.js").is_file());
    let output = Command::new("node").arg(moved.join("main.js")).output();
    let output = output.unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ui: from the shop\n"
    );
}

// [PKG-14]
#[test]
fn a_change_to_a_package_is_compared_with_an_earlier_state() {
    let old = "pub type Money = { cents: i32 }\npub fn euros(count: i32) -> Money { Money { cents: count * 100 } }\n";
    let new = "pub type Money = { cents: i64 }\npub fn zero() -> Money { Money { cents: 0 } }\n";
    let folder = folder_with(
        "packages_changes",
        &[
            ("old/asterion.toml", &manifest("money", &[])),
            ("old/src/lib.ast", old),
            ("new/asterion.toml", &manifest("money", &[])),
            ("new/src/lib.ast", new),
        ],
    );
    let (old, new) = (folder.join("old"), folder.join("new"));
    let compare = |now: &PathBuf, before: &PathBuf| {
        let (now, before) = (now.to_str().unwrap(), before.to_str().unwrap());
        let output = program::asterion(&["publish", "--check", "--against", before, now]);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(
        compare(&new, &old),
        "the first number of the version has to change:\n  \
         first number: `lib.Money` changed\n    before: type = { cents: i32 }\n    \
         now:    type = { cents: i64 }\n  \
         first number: `lib.euros` is gone\n  \
         second number: `lib.zero` is new\n"
    );
    assert_eq!(
        compare(&old, &old),
        "other packages see no change: the third number of the version is enough\n"
    );
    let output = program::asterion(&["publish", new.to_str().unwrap()]);
    assert!(!output.status.success());
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.starts_with("packages cannot be published yet"),
        "{errors}"
    );
}

// [PKG-14]
#[test]
fn a_version_that_is_too_low_for_a_change_is_rejected() {
    let old = "pub fn euros(count: i32) -> i32 { count * 100 }\n";
    let new = "pub fn cents(count: i32) -> i32 { count }\n";
    let versioned =
        |version: &str| format!("[package]\nname = \"money\"\nversion = \"{version}\"\n");
    let folder = folder_with(
        "packages_version_check",
        &[
            ("old/asterion.toml", &versioned("1.4.2")),
            ("old/src/lib.ast", old),
            ("new/asterion.toml", &versioned("1.5.0")),
            ("new/src/lib.ast", new),
        ],
    );
    let (old, new) = (folder.join("old"), folder.join("new"));
    let check = || {
        let (now, before) = (new.to_str().unwrap(), old.to_str().unwrap());
        program::asterion(&["publish", "--check", "--against", before, now])
    };
    let output = check();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "the version is 1.5.0, and the earlier one is 1.4.2: it has to be at least 2.0.0\n"
    );
    fs::write(new.join("asterion.toml"), versioned("2.0.0")).unwrap();
    let output = check();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert!(output.status.success());
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.ends_with("the version 2.0.0 is high enough after 1.4.2\n"),
        "{said}"
    );
}

// [PKG-11]
#[test]
fn a_dependency_with_foreign_code_has_to_be_trusted() {
    let folder = with_foreign_code("packages_trust");
    let file = folder.join("shop/asterion.toml");
    let problem = |trust: &str| {
        fs::write(&file, format!("{}{trust}", manifest("shop", &["ui"]))).unwrap();
        let outcome = run(&folder.join("shop"));
        assert_eq!(outcome.code, Some(1));
        assert_eq!(outcome.output, "", "the program does not run");
        outcome
            .errors
            .replace(&format!("{}/", folder.display()), "")
    };
    assert_eq!(
        problem(""),
        "shop/asterion.toml: the dependency `ui` has `extern` declarations, which can do what \
         no effect shows. To allow that, add it to `foreign` under `[trust]`\n"
    );
    assert_eq!(problem("\n[trust]\nforeign = []\n"), problem(""));
    assert_eq!(
        problem("\n[trust]\nforeign = [\"ui\", \"numbers\"]\n"),
        "shop/asterion.toml: `[trust]` lists `numbers`, which is not a dependency with \
         `extern` declarations. Remove it, so that it is not trusted by mistake later\n"
    );
}

// [PKG-11]
#[test]
fn foreign_code_of_a_dependency_of_a_dependency_has_to_be_trusted_too() {
    let ui = "import std/foreign with IO\n\nextern \"js\" from \"./page.js\" { fn draw() -> Unit does IO }\n\n\
              pub fn show() -> Unit does IO { draw() }\n";
    let files = [
        (
            "shop/src/main.ast",
            "import pages\nimport std/foreign with IO\n\nfn main() -> Unit does IO { pages.first() }\n",
        ),
        ("pages/asterion.toml", &*manifest("pages", &["ui"])),
        (
            "pages/src/lib.ast",
            "import std/foreign with IO\nimport ui\n\npub fn first() -> Unit does IO { ui.show() }\n",
        ),
        ("ui/asterion.toml", &*manifest("ui", &[])),
        ("ui/src/lib.ast", ui),
        (
            "ui/src/page.js",
            "export const draw = () => console.log(\"drawn\");\n",
        ),
    ];
    let folder = folder_with("packages_trust_indirect", &files);
    let file = folder.join("shop/asterion.toml");
    fs::write(&file, manifest("shop", &["pages"])).unwrap();
    let outcome = run(&folder.join("shop"));
    assert!(
        outcome
            .errors
            .contains("the dependency `ui` has `extern` declarations"),
        "{}",
        outcome.errors
    );
    assert_eq!(outcome.code, Some(1));
    let trusting = format!(
        "{}\n[trust]\nforeign = [\"ui\"]\n",
        manifest("shop", &["pages"])
    );
    fs::write(&file, trusting).unwrap();
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "drawn\n");
}

// [PKG-12]
#[test]
fn audit_lists_what_each_dependency_can_do() {
    let numbers = "import std/console with Console\nimport std/clock with Clock\n\n\
                   pub fn one() -> i32 { 1 }\n\
                   pub fn show() -> Unit does Console, Clock { let _ = Clock.now()\n Console.print_line(\"1\") }\n\
                   fn hidden() -> Unit does Console { Console.print(\"\") }\n";
    let main = "import numbers\nimport plain\nimport ui\nimport std/foreign with IO\n\n\
                fn main() -> Unit does IO { ui.show(\"${numbers.one() + plain.two()}\") }\n";
    let ui = "import std/foreign with IO\n\nextern \"js\" from \"./page.js\" { fn draw(text: String) -> Unit does IO }\n\n\
              pub fn show(text: String) -> Unit does IO { draw(text) }\n";
    let trusting = format!(
        "{}\n[trust]\nforeign = [\"ui\"]\n",
        manifest("shop", &["numbers", "plain", "ui"])
    );
    let folder = folder_with(
        "packages_audit",
        &[
            ("shop/asterion.toml", &trusting),
            ("shop/src/main.ast", main),
            ("numbers/asterion.toml", &manifest("numbers", &[])),
            ("numbers/src/lib.ast", numbers),
            ("plain/asterion.toml", &manifest("plain", &[])),
            ("plain/src/lib.ast", "pub fn two() -> i32 { 2 }\n"),
            ("ui/asterion.toml", &manifest("ui", &[])),
            ("ui/src/lib.ast", ui),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "numbers  uses Clock, Console\n\
         plain    uses no system effects\n\
         ui       uses IO, and has `extern` declarations\n"
    );
}

// [MOD-03], [PKG-18]
#[test]
fn test_files_and_dependencies_for_tests_are_only_for_tests() {
    let toml = "[package]\nname = \"shop\"\n\n[dev_dependencies]\nfake_clock = { path = \"../fake_clock\" }\n";
    let main = "import std/console with Console\n\npub(pkg) fn inside() -> i32 { 1 }\n\n\
                fn main() -> Unit does Console { Console.print_line(\"runs\") }\n";
    let beside = "import main\nimport fake_clock\n\n\
                  test \"beside the code\" { assert(main.inside() + fake_clock.now() == 8) }\n";
    let apart = "import main\n\ntest \"in its own folder\" { assert(main.inside() == 1) }\n";
    let folder = folder_with(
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
