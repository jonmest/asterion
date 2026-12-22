//! Foreign code, trust, and what a dependency can do.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::files::folder;
use crate::files::packages::helpers;
use crate::files::run::run;
use crate::program;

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
        helpers::page_manifest("shop", &["ui"])
    );
    helpers::folder_with(
        name,
        &[
            ("shop/asterion.toml", &trusting),
            ("shop/src/main.ast", main),
            (
                "shop/src/page.js",
                "export const own = () => \"from the shop\";\n",
            ),
            ("ui/asterion.toml", &helpers::page_manifest("ui", &[])),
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

// [PKG-11]
#[test]
fn a_dependency_with_foreign_code_has_to_be_trusted() {
    let folder = with_foreign_code("packages_trust");
    let file = folder.join("shop/asterion.toml");
    let problem = |trust: &str| {
        fs::write(
            &file,
            format!("{}{trust}", helpers::page_manifest("shop", &["ui"])),
        )
        .unwrap();
        let outcome = run(&folder.join("shop"));
        assert_eq!(outcome.code, Some(1));
        assert_eq!(outcome.output, "", "the program does not run");
        outcome
            .errors
            .replace(&format!("{}/", folder.display()), "")
    };
    assert_eq!(
        problem(""),
        "shop/asterion.toml: the dependency `ui` has `extern` declarations that the program uses, \
         which can do what no effect shows: `main` reaches `ui.draw` through `ui.show`. To allow \
         that, add it to `foreign` under `[trust]`\n"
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
        (
            "pages/asterion.toml",
            &*helpers::page_manifest("pages", &["ui"]),
        ),
        (
            "pages/src/lib.ast",
            "import std/foreign with IO\nimport ui\n\npub fn first() -> Unit does IO { ui.show() }\n",
        ),
        ("ui/asterion.toml", &*helpers::page_manifest("ui", &[])),
        ("ui/src/lib.ast", ui),
        (
            "ui/src/page.js",
            "export const draw = () => console.log(\"drawn\");\n",
        ),
    ];
    let folder = helpers::folder_with("packages_trust_indirect", &files);
    let file = folder.join("shop/asterion.toml");
    fs::write(&file, helpers::page_manifest("shop", &["pages"])).unwrap();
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
        helpers::page_manifest("shop", &["pages"])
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
        helpers::page_manifest("shop", &["numbers", "plain", "ui"])
    );
    let folder = helpers::folder_with(
        "packages_audit",
        &[
            ("shop/asterion.toml", &trusting),
            ("shop/src/main.ast", main),
            (
                "numbers/asterion.toml",
                &helpers::page_manifest("numbers", &[]),
            ),
            ("numbers/src/lib.ast", numbers),
            ("plain/asterion.toml", &helpers::page_manifest("plain", &[])),
            ("plain/src/lib.ast", "pub fn two() -> i32 { 2 }\n"),
            ("ui/asterion.toml", &helpers::page_manifest("ui", &[])),
            ("ui/src/lib.ast", ui),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "the program uses IO\n\
         numbers  uses Clock, Console\n\
         plain    uses no system effects\n\
         ui       uses IO, and has `extern` declarations\n         \
         `main` reaches `ui.draw` through `ui.show`\n"
    );
}

// [FFI-01], [PKG-11], [PKG-06]
#[test]
fn a_foreign_function_can_be_public_and_the_package_still_needs_trust() {
    let ui = "import std/foreign with IO

extern \"js\" from \"./page.js\" {
  pub fn embedded() -> String does IO
  pub(pkg) fn count() -> i32 does ()
  fn hidden() -> i32 does ()
}

pub fn total() -> i32 { count() + hidden() }
";
    let main = "import std/foreign with IO
import std/console with Console
import ui with embedded, total

fn main() -> Unit does IO, Console { Console.print_line(\"${embedded()} ${total()}\") }
";
    let page = "export const embedded = () => \"page\";\n\
                export const count = () => 1;\n\
                export const hidden = () => 2;\n";
    let trusting = format!(
        "{}\n[trust]\nforeign = [\"ui\"]\n",
        helpers::page_manifest("shop", &["ui"])
    );
    let files = |toml: &str| {
        helpers::folder_with(
            "packages_foreign_pub",
            &[
                ("shop/asterion.toml", toml),
                ("shop/src/main.ast", main),
                ("ui/asterion.toml", &helpers::page_manifest("ui", &[])),
                ("ui/src/lib.ast", ui),
                ("ui/src/page.js", page),
            ],
        )
    };
    let folder = files(&trusting);
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "page 3\n");
    // Visibility does not weaken the trust that foreign code needs.
    let plain = helpers::page_manifest("shop", &["ui"]);
    let outcome = run(&files(&plain).join("shop"));
    assert!(
        outcome
            .errors
            .contains("the dependency `ui` has `extern` declarations"),
        "{}",
        outcome.errors
    );
    // A function that is only visible in its package cannot be imported by another package.
    let private = main.replace("embedded, total", "embedded, total, count");
    fs::write(folder.join("shop/src/main.ast"), private).unwrap();
    let outcome = run(&folder.join("shop"));
    assert!(
        outcome
            .errors
            .contains("error[PKG-06]: `count` can only be used inside of its package"),
        "{}",
        outcome.errors
    );
}
