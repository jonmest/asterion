//! Foreign code, and what a dependency can and may do.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use crate::files::folder;
use crate::files::packages::helpers;
use crate::files::run::run;
use crate::program;

/// A program and a dependency `ui`, which both call JavaScript in a file called `page.js`.
pub(crate) fn with_foreign_code(name: &str) -> PathBuf {
    let main = "import std/foreign (IO)
import ui

extern \"js\" from \"./page.js\" { fn own() -> String does IO }

fn main() -> Unit does IO { ui.show(own()) }
";
    let ui = "import std/foreign (IO)

extern \"js\" from \"./parts/page.js\" { fn draw(text: String) -> Unit does IO }

pub fn show(text: String) -> Unit does IO { draw(text) }
";
    let allowing = helpers::page_manifest("shop", &["ui"]);
    let allowing = helpers::allowing(&allowing, "ui", &["IO"]);
    helpers::folder_with(
        name,
        &[
            ("shop/asterion.toml", &allowing),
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
fn a_line_allows_what_the_program_needs_and_no_more_than_the_package_has() {
    let folder = with_foreign_code("packages_allows");
    let file = folder.join("shop/asterion.toml");
    let plain = helpers::page_manifest("shop", &["ui"]);
    let problem = |manifest: &str| {
        fs::write(&file, manifest).unwrap();
        let outcome = run(&folder.join("shop"));
        assert_eq!(outcome.code, Some(1));
        assert_eq!(outcome.output, "", "the program does not run");
        outcome
            .errors
            .replace(&format!("{}/", folder.display()), "")
    };
    assert_eq!(
        problem(&plain),
        "error[PKG-11]: `ui` uses `IO`, which `allows` in `asterion.toml` does not list
 --> \
         shop/asterion.toml:6:1
  |
6 | ui = { path = \"../ui\" }
  | ^^
  |
  = note: `ui.draw` \
         is foreign code, which can do anything, also what its type does not say, and `main` \
         calls it through `ui.show`
  = note: if that is right, write `ui = { path = \"../ui\", \
         allows = [\"IO\"] }`
  = see: asterion doc PKG-11

"
    );
    let nothing = problem(&helpers::allowing(&plain, "ui", &[]));
    assert!(
        nothing.contains("`ui` uses `IO`, which `allows` in `asterion.toml` does not list"),
        "{nothing}"
    );
    assert_eq!(
        problem(&helpers::allowing(&plain, "ui", &["IO", "Files"])),
        "error[PKG-11]: `allows` lists `Files` for `ui`, but no public function of `ui` uses it
 --> \
         shop/asterion.toml:6:40
  |
6 | ui = { path = \"../ui\", allows = [\"IO\", \"Files\"] }
  \
         |                                        ^^^^^^^
  |
  = note: remove it, so that you are \
         told if a later version starts to use it
  = see: asterion doc PKG-11

"
    );
}

// [PKG-11]
#[test]
fn foreign_code_of_a_dependency_of_a_dependency_has_to_be_allowed_too() {
    let ui = "import std/foreign (IO)\n\nextern \"js\" from \"./page.js\" { fn draw() -> Unit does IO }\n\n\
              pub fn show() -> Unit does IO { draw() }\n";
    let files = [
        (
            "shop/src/main.ast",
            "import pages\nimport std/foreign (IO)\n\nfn main() -> Unit does IO { pages.first() }\n",
        ),
        (
            "pages/asterion.toml",
            &*helpers::page_manifest("pages", &["ui"]),
        ),
        (
            "pages/src/lib.ast",
            "import std/foreign (IO)\nimport ui\n\npub fn first() -> Unit does IO { ui.show() }\n",
        ),
        ("ui/asterion.toml", &*helpers::page_manifest("ui", &[])),
        ("ui/src/lib.ast", ui),
        (
            "ui/src/page.js",
            "export const draw = () => console.log(\"drawn\");\n",
        ),
    ];
    let folder = helpers::folder_with("packages_allows_indirect", &files);
    let file = folder.join("shop/asterion.toml");
    fs::write(&file, helpers::page_manifest("shop", &["pages"])).unwrap();
    let outcome = run(&folder.join("shop"));
    assert!(
        outcome
            .errors
            .contains("`pages` uses `IO`, which `allows` in `asterion.toml` does not list"),
        "{}",
        outcome.errors
    );
    assert_eq!(outcome.code, Some(1));
    let allowing = helpers::page_manifest("shop", &["pages"]);
    let allowing = helpers::allowing(&allowing, "pages", &["IO"]);
    fs::write(&file, allowing).unwrap();
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "drawn\n");
}

// [PKG-12]
#[test]
fn audit_lists_what_each_dependency_can_do() {
    let numbers = "import std/time (Clock)\n\n\
                   pub fn one() -> i32 { 1 }\n\
                   pub fn show() -> Unit does Console, Clock { let _ = Clock.now()\n print_line(\"1\") }\n\
                   fn hidden() -> Unit does Console { print(\"\") }\n";
    let main = "import numbers\nimport plain\nimport ui\nimport std/foreign (IO)\n\n\
                fn main() -> Unit does IO { ui.show(\"${numbers.one() + plain.two()}\") }\n";
    let ui = "import std/foreign (IO)\n\nextern \"js\" from \"./page.js\" { fn draw(text: String) -> Unit does IO }\n\n\
              pub fn show(text: String) -> Unit does IO { draw(text) }\n";
    let allowing = helpers::page_manifest("shop", &["numbers", "plain", "ui"]);
    let allowing = helpers::allowing(&allowing, "ui", &["IO"]);
    let folder = helpers::folder_with(
        "packages_audit",
        &[
            ("shop/asterion.toml", &allowing),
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
         numbers  has Clock, Console\n\
         plain    has no system effects\n\
         ui       has IO, and `extern` declarations\n           \
         `IO` is allowed: `main` calls the foreign code `ui.draw` through `ui.show`\n"
    );
}

// [FFI-01], [PKG-11], [PKG-06]
#[test]
fn a_foreign_function_can_be_public_and_still_has_to_be_allowed() {
    let ui = "import std/foreign (IO)

extern \"js\" from \"./page.js\" {
  pub fn embedded() -> String does IO
  pub(pkg) fn count() -> i32 does ()
  fn hidden() -> i32 does ()
}

pub fn total() -> i32 { count() + hidden() }
";
    let main = "import std/foreign (IO)
import ui (embedded, total)

fn main() -> Unit does IO, Console { print_line(\"${embedded()} ${total()}\") }
";
    let page = "export const embedded = () => \"page\";\n\
                export const count = () => 1;\n\
                export const hidden = () => 2;\n";
    let allowing = helpers::page_manifest("shop", &["ui"]);
    let allowing = helpers::allowing(&allowing, "ui", &["IO"]);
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
    let folder = files(&allowing);
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "page 3\n");
    // Visibility changes nothing about what foreign code needs.
    let plain = helpers::page_manifest("shop", &["ui"]);
    let outcome = run(&files(&plain).join("shop"));
    assert!(
        outcome
            .errors
            .contains("`ui` uses `IO`, which `allows` in `asterion.toml` does not list"),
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
            .contains("error[PKG-06]: `count` can be used only in the package that declares it"),
        "{}",
        outcome.errors
    );
}
