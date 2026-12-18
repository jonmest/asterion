//! Programs that consist of several packages.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::folder;
use crate::files::run::{Outcome, run};
use crate::program;

/// Creates the folder `name` with `files` in it: the path of each, and its content.
pub(crate) fn folder_with(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let folder = folder::empty(name);
    for (path, content) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    folder
}

/// An `asterion.toml` with a name and dependencies in folders next to the package.
pub(crate) fn manifest(name: &str, dependencies: &[&str]) -> String {
    let lines = dependencies
        .iter()
        .map(|dependency| format!("{dependency} = {{ path = \"../{dependency}\" }}\n"));
    let lines: String = lines.collect();
    format!("[package]\nname = \"{name}\"\n\n[dependencies]\n{lines}")
}

/// What `asterion run` says about packages that cannot be used.
pub(crate) fn problem(name: &str, files: &[(&str, &str)]) -> String {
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
    let later = problem(
        "packages_later",
        &[
            (
                "shop/asterion.toml",
                "[package]\nname = \"shop\"\nasterion = \"1.0\"\n",
            ),
            main,
        ],
    );
    assert_eq!(
        later,
        "shop/asterion.toml: `asterion` is not supported yet\n"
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
pub(crate) fn with_foreign_code(name: &str) -> PathBuf {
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

/// A manifest with the layers that `layers` lists.
fn layered(name: &str, layers: &str) -> String {
    format!("[package]\nname = \"{name}\"\n\n[layers]\n{layers}")
}

/// A dependency `money` and one called `numbers`, which are used by the layer tests.
fn plain_dependencies(files: &mut Vec<(String, String)>) {
    files.push(("money/asterion.toml".to_owned(), manifest("money", &[])));
    files.push((
        "money/src/lib.ast".to_owned(),
        "pub fn cents() -> i32 { 100 }\n".to_owned(),
    ));
    files.push(("numbers/asterion.toml".to_owned(), manifest("numbers", &[])));
    files.push((
        "numbers/src/lib.ast".to_owned(),
        "pub fn one() -> i32 { 1 }\n".to_owned(),
    ));
}

// [PKG-09]
#[test]
fn a_layer_imports_from_a_layer_that_it_uses() {
    let manifest = layered(
        "shop",
        "domain = { modules = [\"domain\"], uses = [] }\n\
         app = { modules = [\"app\"], uses = [\"domain\"] }\n",
    );
    let folder = folder_with(
        "packages_layers_allowed",
        &[
            ("shop/asterion.toml", &manifest),
            (
                "shop/src/main.ast",
                "import app\nimport domain\nimport std/console with Console\n\n\
                 fn main() -> Unit does Console { Console.print_line(\"${app.answer()} ${domain.base()}\") }\n",
            ),
            ("shop/src/domain.ast", "pub fn base() -> i32 { 40 }\n"),
            (
                "shop/src/app.ast",
                "import domain with base\n\npub fn answer() -> i32 { base() + 2 }\n",
            ),
        ],
    );
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "42 40\n");
    assert_eq!(outcome.code, Some(0));
}

// [PKG-09]
#[test]
fn a_layer_cannot_import_a_layer_that_it_does_not_use() {
    let manifest = layered(
        "shop",
        "domain = { modules = [\"domain\"], uses = [] }\n\
         app = { modules = [\"app\"], uses = [\"domain\"] }\n",
    );
    let errors = problem(
        "packages_layers_uses",
        &[
            ("shop/asterion.toml", &manifest),
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
            ("shop/src/app.ast", "pub fn answer() -> i32 { 1 }\n"),
            (
                "shop/src/domain.ast",
                "import app with answer\n\npub fn base() -> i32 { answer() }\n",
            ),
        ],
    );
    assert!(
        errors.contains("error[PKG-09]: the layer `domain` cannot import from the layer `app`"),
        "{errors}"
    );
}

// [PKG-09]
#[test]
fn a_layer_imports_only_dependencies_that_it_lists() {
    let manifest = "[package]\nname = \"shop\"\n\n\
                    [dependencies]\nmoney = { path = \"../money\" }\n\
                    numbers = { path = \"../numbers\" }\n\n\
                    [layers]\n\
                    domain = { modules = [\"domain\"], uses = [], packages = [\"numbers\"] }\n"
        .to_owned();
    let mut files = vec![
        ("shop/asterion.toml".to_owned(), manifest),
        (
            "shop/src/main.ast".to_owned(),
            "fn main() -> Unit {}\n".to_owned(),
        ),
        (
            "shop/src/domain.ast".to_owned(),
            "import money\n\npub fn base() -> i32 { money.cents() }\n".to_owned(),
        ),
    ];
    plain_dependencies(&mut files);
    let borrowed: Vec<_> = files
        .iter()
        .map(|(path, content)| (path.as_str(), content.as_str()))
        .collect();
    let errors = problem("packages_layers_packages", &borrowed);
    assert!(
        errors.contains("error[PKG-09]: the layer `domain` cannot import the dependency `money`"),
        "{errors}"
    );
}

// [PKG-09]
#[test]
fn every_module_belongs_to_a_layer() {
    let manifest = layered("shop", "domain = { modules = [\"domain\"], uses = [] }\n");
    let errors = problem(
        "packages_layers_missing",
        &[
            ("shop/asterion.toml", &manifest),
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
            ("shop/src/domain.ast", "pub fn base() -> i32 { 1 }\n"),
            ("shop/src/billing.ast", "pub fn bill() -> i32 { 2 }\n"),
        ],
    );
    assert!(
        errors.contains("error[PKG-09]: the module `billing` is in no layer"),
        "{errors}"
    );
}

// [PKG-09]
#[test]
fn only_a_layer_with_foreign_may_contain_extern_declarations() {
    let forbidden = {
        let manifest = layered(
            "shop",
            "domain = { modules = [\"domain\"], uses = [] }\n\
             adapters = { modules = [\"adapters\"], uses = [\"domain\"] }\n",
        );
        problem(
            "packages_layers_no_foreign",
            &[
                ("shop/asterion.toml", &manifest),
                ("shop/src/main.ast", "fn main() -> Unit {}\n"),
                ("shop/src/domain.ast", "pub fn base() -> i32 { 1 }\n"),
                (
                    "shop/src/adapters.ast",
                    "extern \"js\" from \"./page.js\" { fn now() -> i64 does IO }\n",
                ),
            ],
        )
    };
    assert!(
        forbidden
            .contains("error[PKG-09]: the layer `adapters` cannot contain `extern` declarations"),
        "{forbidden}"
    );
    let allowed = {
        let manifest = layered(
            "shop",
            "domain = { modules = [\"domain\"], uses = [] }\n\
             adapters = { modules = [\"adapters\"], uses = [\"domain\"], foreign = true }\n",
        );
        folder_with(
            "packages_layers_foreign",
            &[
                ("shop/asterion.toml", &manifest),
                ("shop/src/main.ast", "fn main() -> Unit {}\n"),
                ("shop/src/domain.ast", "pub fn base() -> i32 { 1 }\n"),
                (
                    "shop/src/adapters.ast",
                    "import std/foreign with IO\n\n\
                     extern \"js\" from \"./page.js\" { fn now() -> i64 does IO }\n\n\
                     pub fn gate() -> Unit does IO { let _ = now() }\n",
                ),
                ("shop/src/page.js", "export const now = () => 1;\n"),
            ],
        )
    };
    let outcome = run(&allowed.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.code, Some(0));
}

// [PKG-09]
#[test]
fn a_module_in_no_layer_has_no_extern_declarations() {
    let manifest = layered(
        "shop",
        "adapters = { modules = [\"adapters\"], uses = [], foreign = true }\n",
    );
    let found = problem(
        "packages_layers_foreign_in_main",
        &[
            ("shop/asterion.toml", &manifest),
            (
                "shop/src/main.ast",
                "extern \"js\" from \"./page.js\" { fn now() -> i64 does IO }\n\n\
                 fn main() -> Unit {}\n",
            ),
            ("shop/src/adapters.ast", "pub fn gate() -> i32 { 1 }\n"),
        ],
    );
    let wanted = "error[PKG-09]: this module is in no layer, so it cannot contain `extern` \
                  declarations";
    assert!(found.contains(wanted), "{found}");
}

// [PKG-09]
#[test]
fn main_and_test_files_import_from_every_layer() {
    let manifest = layered(
        "shop",
        "domain = { modules = [\"domain\"], uses = [] }\n\
         app = { modules = [\"app\"], uses = [\"domain\"] }\n\
         adapters = { modules = [\"adapters\"], uses = [\"domain\", \"app\"], foreign = true }\n",
    );
    let imports = "import domain\nimport app\nimport adapters\n";
    let folder = folder_with(
        "packages_layers_edges",
        &[
            ("shop/asterion.toml", &manifest),
            (
                "shop/src/main.ast",
                &format!(
                    "{imports}fn main() -> Unit {{ let _ = domain.base() + app.answer() + adapters.gate() }}\n"
                ),
            ),
            (
                "shop/src/all_test.ast",
                &format!(
                    "{imports}test \"from every layer\" {{ assert(domain.base() + app.answer() + adapters.gate() == 4) }}\n"
                ),
            ),
            ("shop/src/domain.ast", "pub fn base() -> i32 { 1 }\n"),
            (
                "shop/src/app.ast",
                "import domain with base\n\npub fn answer() -> i32 { base() }\n",
            ),
            (
                "shop/src/adapters.ast",
                "import app with answer\nimport domain with base\n\n\
                 pub fn gate() -> i32 { base() + answer() }\n",
            ),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok all_test: from every layer\n1 of 1 tests passed\n"
    );
    let outcome = run(&shop);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.code, Some(0));
}

const MEMBER: &str = "import std/console with Console

fn main() -> Unit does Console { Console.print_line(\"here\") }

test \"of a member\" { assert(true) }
";

/// A workspace with the packages `shop` and `tools/check`, and `more` in its `asterion.toml`.
fn workspace(name: &str, list: &str) -> PathBuf {
    folder_with(
        name,
        &[
            (
                "asterion.toml",
                &format!("[workspace]\npackages = {list}\n"),
            ),
            ("shop/asterion.toml", &manifest("shop", &[])),
            ("shop/src/main.ast", MEMBER),
            ("tools/check/asterion.toml", &manifest("check", &[])),
            ("tools/check/src/main.ast", MEMBER),
        ],
    )
}

// [PKG-04]
#[test]
fn a_command_in_a_workspace_runs_for_each_of_its_packages() {
    let folder = workspace("workspace_commands", "[\"shop\", \"tools/check\"]");
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{errors}");
    assert_eq!(errors, "");
    let results = String::from_utf8(output.stdout).unwrap();
    let results = results.replace(&format!("{}/", folder.display()), "");
    let (first, second) = (results.find("shop:\n"), results.find("tools/check:\n"));
    assert!(first.is_some() && first < second, "{results}");
    assert_eq!(
        results.matches("1 of 1 tests passed").count(),
        2,
        "{results}"
    );
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
    assert!(built.status.success());
    assert!(folder.join("shop/dist/main.js").is_file());
    assert!(folder.join("tools/check/dist/main.js").is_file());
    // A single package of it is used as before.
    assert_eq!(run(&folder.join("shop")).output, "here\n");
    let whole = run(&folder);
    assert_eq!(whole.code, Some(1));
    assert!(
        whole.errors.ends_with(
            "this file describes a workspace, not a package: name one of its packages\n"
        ),
        "{}",
        whole.errors
    );
}

// [PKG-04]
#[test]
fn a_workspace_lists_folders_with_packages_and_nothing_else() {
    let problem = |name: &str, list: &str| {
        let folder = workspace(name, list);
        let output = program::asterion(&["test", folder.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1));
        let errors = String::from_utf8(output.stderr).unwrap();
        errors.replace(&format!("{}/", folder.display()), "")
    };
    assert_eq!(
        problem("workspace_outside", "[\"../shop\"]"),
        "asterion.toml: the package `../shop` has to be a folder inside the workspace, without `..`\n"
    );
    assert_eq!(
        problem("workspace_twice", "[\"shop\", \"shop\"]"),
        "asterion.toml: the package `shop` is in the list twice\n"
    );
    assert_eq!(
        problem("workspace_no_package", "[\"tools\"]"),
        "asterion.toml: the folder `tools` has no `asterion.toml` of a package\n"
    );
    assert!(problem("workspace_no_list", "\"shop\"").contains("`[workspace]` needs the folders"));
    let mixed = problem("workspace_mixed", "[\"shop\"]\n[package]\nname = \"all\"");
    assert!(mixed.contains("so `package` cannot be in it"), "{mixed}");
}

// [PKG-04]
#[test]
fn a_mistake_in_a_workspace_does_not_concern_a_package_that_it_does_not_list() {
    let folder = workspace("workspace_unrelated", "[\"missing\"]");
    assert_eq!(run(&folder.join("tools/check")).output, "here\n");
    assert!(!folder.join("asterion.lock").exists());
}

#[cfg(unix)]
// [PKG-04]
#[test]
fn a_package_of_a_workspace_is_not_a_link_out_of_it() {
    use std::os::unix::fs::symlink;

    let folder = workspace("workspace_link/inside", "[\"shop\", \"away\"]");
    let outside = folder.parent().unwrap().join("outside");
    fs::create_dir_all(outside.join("src")).unwrap();
    fs::write(outside.join("asterion.toml"), manifest("away", &[])).unwrap();
    fs::write(outside.join("src/main.ast"), MEMBER).unwrap();
    symlink(&outside, folder.join("away")).unwrap();
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.ends_with(
            "the package `away` has to be a folder inside the workspace, without `..`\n"
        ),
        "{errors}"
    );
}

// [PKG-04]
#[test]
fn a_package_of_a_workspace_is_not_below_another_workspace() {
    let problem = |folder: &Path| {
        let output = program::asterion(&["test", folder.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1));
        let errors = String::from_utf8(output.stderr).unwrap();
        errors.replace(&format!("{}/", folder.display()), "")
    };
    let folder = workspace("workspace_nested", "[\"shop\", \"tools/check\"]");
    let inner = "[workspace]\npackages = [\"other\"]\n";
    fs::write(folder.join("tools/asterion.toml"), inner).unwrap();
    assert_eq!(
        problem(&folder),
        "asterion.toml: the package `tools/check` is inside of another workspace, tools, and a \
         package belongs to the nearest workspace above it: list it there, or move it\n"
    );
    // A folder that is not there has no package. It is not outside.
    let folder = workspace("workspace_missing", "[\"missing\"]");
    assert_eq!(
        problem(&folder),
        "asterion.toml: the folder `missing` has no `asterion.toml` of a package\n"
    );
}

// [PKG-04]
#[test]
fn a_broken_workspace_does_not_concern_a_package_that_it_does_not_list() {
    let list = "[\"shop\"]\n[package]\nname = \"all\"";
    let folder = workspace("workspace_broken_above", list);
    assert_eq!(run(&folder.join("tools/check")).output, "here\n");
    // The package that it lists is told.
    let listed = run(&folder.join("shop"));
    assert!(
        listed.errors.contains("so `package` cannot be in it"),
        "{}",
        listed.errors
    );
}

// [PKG-04]
#[test]
fn a_build_of_a_workspace_names_each_package_above_what_it_wrote() {
    let folder = workspace("workspace_build_headings", "[\"shop\", \"tools/check\"]");
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
    assert!(built.status.success());
    assert_eq!(String::from_utf8(built.stdout).unwrap(), "");
    let errors = String::from_utf8(built.stderr).unwrap();
    let errors = errors.replace(&format!("{}/", folder.display()), "");
    assert_eq!(
        errors,
        "shop:\nwrote shop/dist/main.js\ntools/check:\nwrote tools/check/dist/main.js\n"
    );
}

// [PKG-14]
#[test]
fn the_message_about_a_low_version_fits_a_version_with_a_tag() {
    let old = "pub fn euros(count: i32) -> i32 { count * 100 }\n";
    let new = "pub fn cents(count: i32) -> i32 { count }\n";
    let versioned =
        |version: &str| format!("[package]\nname = \"money\"\nversion = \"{version}\"\n");
    let problem = |name: &str, before: (&str, &str), now: (&str, &str)| {
        let files = [
            ("old/asterion.toml", &*versioned(before.0)),
            ("old/src/lib.ast", before.1),
            ("new/asterion.toml", &*versioned(now.0)),
            ("new/src/lib.ast", now.1),
        ];
        let folder = folder_with(name, &files);
        let (old, new) = (folder.join("old"), folder.join("new"));
        let (now, before) = (new.to_str().unwrap(), old.to_str().unwrap());
        let output = program::asterion(&["publish", "--check", "--against", before, now]);
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stderr).unwrap()
    };
    assert_eq!(
        problem(
            "version_tag_same",
            ("2.0.0-beta.1", old),
            ("2.0.0-beta.1", new)
        ),
        "the version is 2.0.0-beta.1, and the earlier one is 2.0.0-beta.1: it has to be a later \
         version with the numbers 2.0.0, or at least 3.0.0\n"
    );
    assert_eq!(
        problem(
            "version_back_unchanged",
            ("2.0.0", old),
            ("2.0.0-beta.1", old)
        ),
        "the version is 2.0.0-beta.1, and the earlier one is 2.0.0: it has to be 2.0.0 or higher\n"
    );
    assert_eq!(
        problem("version_tag_other", ("2.0.0-beta.1", old), ("2.0.1", new)),
        "the version is 2.0.1, and the earlier one is 2.0.0-beta.1: it has to be a later \
         version with the numbers 2.0.0, or at least 3.0.0\n"
    );
    assert_eq!(
        problem("version_same_changed", ("2.0.0", old), ("2.0.0", new)),
        "the version is 2.0.0, and the earlier one is 2.0.0: it has to be at least 3.0.0\n"
    );
}

#[cfg(unix)]
// [PKG-04]
#[test]
fn a_link_to_a_package_of_another_workspace_is_not_a_package_of_this_one() {
    use std::os::unix::fs::symlink;

    let folder = workspace("workspace_link_nested", "[\"shop\", \"link\"]");
    let inner = "[workspace]\npackages = [\"check\"]\n";
    fs::write(folder.join("tools/asterion.toml"), inner).unwrap();
    symlink(folder.join("tools/check"), folder.join("link")).unwrap();
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("the package `link` is inside of another workspace, tools,"),
        "{errors}"
    );
    // A link that leads out is outside, whatever is there.
    let folder = workspace("workspace_link_away/inside", "[\"shop\", \"away\"]");
    symlink(folder.parent().unwrap(), folder.join("away")).unwrap();
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("`away` has to be a folder inside the workspace"),
        "{errors}"
    );
}

/// Runs `asterion` in `folder`.
fn asterion_in(folder: &Path, arguments: &[&str]) -> Outcome {
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .current_dir(folder)
        .output()
        .unwrap();
    Outcome {
        code: output.status.code(),
        output: String::from_utf8(output.stdout).unwrap(),
        errors: String::from_utf8(output.stderr).unwrap(),
    }
}

/// An empty folder for one test of `asterion new` or `asterion init`.
fn empty_for_new(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("new")
        .join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// The paths of all files in `folder` and its folders, from `folder`, in order.
fn listed(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let inside = path.strip_prefix(folder).unwrap();
                found.push(inside.to_str().unwrap().replace('\\', "/"));
            }
        }
    }
    found.sort();
    found
}

/// What a name of a package may be (PKG-02).
const ALLOWED: &str = "a name starts with a small letter or `_`, goes on with letters, digits, \
                       and `_`, and is not a keyword, `_`, or `std`";

// [PKG-20], [PKG-01]
#[test]
fn a_new_program_runs_and_its_test_passes() {
    let base = empty_for_new("program");
    let made = asterion_in(&base, &["new", "hello"]);
    assert_eq!(made.errors, "");
    assert_eq!(made.code, Some(0));
    assert_eq!(
        made.output,
        "wrote hello/asterion.toml\nwrote hello/src/main.ast\nwrote hello/.gitignore\n\n\
         try:\n  asterion run hello\n  asterion test hello\n  asterion build hello\n"
    );
    let hello = base.join("hello");
    assert_eq!(
        fs::read_to_string(hello.join("asterion.toml")).unwrap(),
        "[package]\nname = \"hello\"\nversion = \"0.1.0\"\n"
    );
    assert_eq!(
        fs::read_to_string(hello.join(".gitignore")).unwrap(),
        "dist/\n"
    );

    let ran = asterion_in(&base, &["run", "hello"]);
    assert_eq!(ran.errors, "");
    assert_eq!(ran.output, "Hello, world!\n");
    assert_eq!(ran.code, Some(0));

    let tested = asterion_in(&base, &["test", "hello"]);
    assert_eq!(tested.errors, "");
    assert!(
        tested.output.ends_with("1 of 1 tests passed\n"),
        "{}",
        tested.output
    );
    assert_eq!(tested.code, Some(0));
}

// [PKG-20], [ARC-24], [PKG-19]
#[test]
fn a_new_program_is_formatted_and_builds() {
    let base = empty_for_new("program_built");
    let made = asterion_in(&base, &["new", "hello"]);
    assert_eq!(made.code, Some(0), "{}", made.errors);
    let hello = base.join("hello");

    let formatted = asterion_in(&hello, &["fmt", "--check"]);
    assert_eq!(formatted.errors, "");
    assert_eq!(formatted.code, Some(0));

    let built = asterion_in(&hello, &["build"]);
    assert_eq!(built.code, Some(0), "{}", built.errors);
    assert!(hello.join("dist/main.js").is_file());
}

// [PKG-20], [PKG-05]
#[test]
fn a_new_library_has_tests_and_no_main() {
    let base = empty_for_new("library");
    let made = asterion_in(&base, &["new", "greetings", "--library"]);
    assert_eq!(made.errors, "");
    assert_eq!(made.code, Some(0));
    assert_eq!(
        made.output,
        "wrote greetings/asterion.toml\nwrote greetings/src/lib.ast\nwrote greetings/.gitignore\n\n\
         try:\n  asterion test greetings\n"
    );
    let greetings = base.join("greetings");
    assert_eq!(
        listed(&greetings),
        [".gitignore", "asterion.toml", "src/lib.ast"]
    );

    let tested = asterion_in(&greetings, &["test"]);
    assert_eq!(tested.errors, "");
    assert!(
        tested.output.ends_with("1 of 1 tests passed\n"),
        "{}",
        tested.output
    );
    assert_eq!(tested.code, Some(0));

    let formatted = asterion_in(&greetings, &["fmt", "--check"]);
    assert_eq!(formatted.code, Some(0), "{}", formatted.errors);

    let ran = asterion_in(&greetings, &["run"]);
    assert_eq!(
        ran.errors,
        ".: a program needs a function `main` in `main.ast`\n"
    );
    assert_eq!(ran.code, Some(1));
}

// [PKG-20]
#[test]
fn a_folder_that_exists_is_kept() {
    let base = empty_for_new("exists");
    fs::create_dir_all(base.join("hello")).unwrap();
    fs::write(base.join("hello/notes.txt"), "mine").unwrap();
    let made = asterion_in(&base, &["new", "hello"]);
    assert_eq!(made.code, Some(1));
    assert_eq!(made.output, "");
    assert_eq!(
        made.errors,
        "`hello` exists already: choose another name, or use `asterion init` in that folder\n"
    );
    assert_eq!(listed(&base), ["hello/notes.txt"]);
}

// [PKG-20]
#[test]
fn init_refuses_a_package() {
    let base = empty_for_new("package");
    fs::write(base.join("asterion.toml"), "[package]\nname = \"other\"\n").unwrap();
    let made = asterion_in(&base, &["init"]);
    assert_eq!(made.code, Some(1));
    assert_eq!(made.output, "");
    assert_eq!(
        made.errors,
        "this folder has an `asterion.toml` already, so it is a package already\n"
    );
    assert_eq!(listed(&base), ["asterion.toml"]);
    assert_eq!(
        fs::read_to_string(base.join("asterion.toml")).unwrap(),
        "[package]\nname = \"other\"\n"
    );
}

// [PKG-20], [PKG-02]
#[test]
fn a_bad_name_is_refused() {
    let base = empty_for_new("bad_name");
    let made = asterion_in(&base, &["new", "my-app"]);
    assert_eq!(made.code, Some(1));
    assert_eq!(made.output, "");
    assert_eq!(
        made.errors,
        format!("`my-app` cannot be the name of a package: {ALLOWED}; `my_app` would be one\n")
    );
    let keyword = asterion_in(&base, &["new", "std", "--library"]);
    assert_eq!(keyword.code, Some(1));
    assert_eq!(
        keyword.errors,
        format!("`std` cannot be the name of a package: {ALLOWED}\n")
    );
    assert_eq!(listed(&base), Vec::<String>::new());
}

// [PKG-20], [PKG-02]
#[test]
fn init_refuses_a_folder_with_a_bad_name() {
    let base = empty_for_new("my-app");
    fs::write(base.join("notes.txt"), "mine").unwrap();
    let made = asterion_in(&base, &["init"]);
    assert_eq!(made.code, Some(1));
    assert_eq!(made.output, "");
    assert_eq!(
        made.errors,
        format!(
            "`my-app` cannot be the name of a package: {ALLOWED}; `asterion init` uses the name of \
             the folder, so rename it, for example to `my_app`\n"
        )
    );
    assert_eq!(listed(&base), ["notes.txt"]);
}

// [PKG-20]
#[test]
fn init_keeps_the_files_that_exist() {
    let base = empty_for_new("own_files");
    let main = "fn main() -> Unit {  }\n// mine\n";
    fs::create_dir_all(base.join("src")).unwrap();
    fs::write(base.join("src/main.ast"), main).unwrap();
    fs::write(base.join(".gitignore"), "target/\n").unwrap();
    let made = asterion_in(&base, &["init"]);
    assert_eq!(made.errors, "");
    assert_eq!(made.code, Some(0));
    assert_eq!(
        made.output,
        "wrote asterion.toml\nkept src/main.ast\nkept .gitignore\n\n\
         try:\n  asterion run\n  asterion test\n  asterion build\n"
    );
    assert_eq!(
        fs::read(base.join("src/main.ast")).unwrap(),
        main.as_bytes()
    );
    assert_eq!(
        fs::read_to_string(base.join(".gitignore")).unwrap(),
        "target/\n"
    );
    assert_eq!(
        fs::read_to_string(base.join("asterion.toml")).unwrap(),
        "[package]\nname = \"own_files\"\nversion = \"0.1.0\"\n"
    );
}

// [PKG-20]
#[test]
fn init_makes_a_library_in_an_empty_folder() {
    let base = empty_for_new("init_library");
    let made = asterion_in(&base, &["init", "--library"]);
    assert_eq!(made.code, Some(0), "{}", made.errors);
    assert_eq!(
        listed(&base),
        [".gitignore", "asterion.toml", "src/lib.ast"]
    );
    let tested = asterion_in(&base, &["test"]);
    assert_eq!(tested.code, Some(0), "{}", tested.output);
}
