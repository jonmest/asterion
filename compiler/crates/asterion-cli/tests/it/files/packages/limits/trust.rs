//! Trust for the foreign code that a program reaches, and only for that.

use std::fs;
use std::path::PathBuf;

use crate::files::packages::helpers;
use crate::files::run::run;
use crate::program;

/// A dependency `ui` with foreign code, which its functions reach in several ways, and a function
/// that does not reach it.
const UI: &str = "import std/foreign with IO

extern \"js\" from \"./page.js\" {
  pub fn draw(text: String) -> Unit does IO
  fn measure(text: String) -> i32 does ()
}

pub fn show(text: String) -> Unit does IO { draw(text) }

pub fn html(text: String) -> String { \"<p>${text}</p>\" }

pub type Painter = { paint: fn(String) -> Unit does IO }

pub fn painter() -> Painter { Painter { paint: fn(text) draw(text) } }

pub let size: i32 = measure(\"size\")

pub type Widget = { text: String }

pub fn widget(text: String) -> Widget { Widget { text: text } }

impl Display for Widget {
  fn display(self) -> String { \"widget ${measure(self.text)}\" }
}
";

const PAGE: &str = "console.log(\"page.js loaded\");
export const draw = (text) => console.log(\"ui:\", text);
export const measure = (text) => text.length;
";

/// The program `shop` with `main`, which depends on `ui`, and trusts nothing. `main` is the code
/// after the imports, and imports `Console` if it starts with `fn main() -> Unit does Console`, and
/// `IO` otherwise.
fn shop(name: &str, main: &str) -> PathBuf {
    let main = format!("{}{main}", imports(main, "ui"));
    helpers::folder_with(
        name,
        &[
            (
                "shop/asterion.toml",
                &helpers::page_manifest("shop", &["ui"]),
            ),
            ("shop/src/main.ast", &main),
            ("ui/asterion.toml", &helpers::page_manifest("ui", &[])),
            ("ui/src/lib.ast", UI),
            ("ui/src/page.js", PAGE),
        ],
    )
}

/// The imports of `main`, which uses the package `package`.
fn imports(main: &str, package: &str) -> String {
    let effect = if main.starts_with("fn main() -> Unit does Console") {
        ""
    } else {
        "import std/foreign with IO"
    };
    format!("{effect}\nimport {package}\n\n")
}

/// What `asterion run` says about `shop` with this `main`, which has to be refused.
fn refused(name: &str, main: &str) -> String {
    let folder = shop(name, main);
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.code, Some(1), "{}", outcome.errors);
    assert_eq!(outcome.output, "", "the program does not run");
    outcome
        .errors
        .replace(&format!("{}/", folder.display()), "")
}

/// The message for foreign code of `ui` that `main` reaches through `way`.
fn wanted(way: &str) -> String {
    format!(
        "shop/asterion.toml: the dependency `ui` has `extern` declarations that the program \
         uses, which can do what no effect shows: {way}. To allow that, add it to `foreign` under \
         `[trust]`\n"
    )
}

// [PKG-11], [PKG-19]
#[test]
fn foreign_code_that_the_program_does_not_reach_needs_no_trust() {
    let folder = shop(
        "trust_not_reached",
        "import std/core/console\n\nfn main() -> Unit does Console { Console.print_line(ui.html(\"hi\")) }\n",
    );
    let shop = folder.join("shop");
    let outcome = run(&shop);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "<p>hi</p>\n", "`page.js` is not loaded");
    let built = program::asterion(&["build", shop.to_str().unwrap()]);
    assert!(built.status.success(), "{built:?}");
    assert!(!shop.join("dist/foreign-ui").exists());
    let main = fs::read_to_string(shop.join("dist/main.js")).unwrap();
    assert!(!main.contains("page.js"));
    let record = fs::read_to_string(shop.join("dist/build.json")).unwrap();
    assert!(record.contains("\"foreign\": false"), "{record}");
    assert!(
        record.contains(
            "{ \"name\": \"ui\", \"version\": null, \"effects\": [\"IO\"], \"foreign\": true"
        ),
        "{record}"
    );
}

// [PKG-11]
#[test]
fn foreign_code_that_main_calls_needs_trust() {
    let main = "fn main() -> Unit does IO { ui.draw(\"x\") }\n";
    let message = refused("trust_direct", main);
    assert_eq!(message, wanted("`main` reaches `ui.draw`"));
}

// [PKG-11]
#[test]
fn foreign_code_behind_other_functions_needs_trust() {
    let main = "fn main() -> Unit does IO { paint(\"x\") }\n\n\
                fn paint(text: String) -> Unit does IO { ui.show(text) }\n";
    let message = refused("trust_behind_functions", main);
    assert_eq!(
        message,
        wanted("`main` reaches `ui.draw` through `main.paint`, then `ui.show`")
    );
}

// [PKG-11]
#[test]
fn foreign_code_in_an_implementation_needs_trust() {
    let main = "import std/core/console\n\nfn main() -> Unit does Console { Console.print_line(\"${ui.widget(\"abc\")}\") }\n";
    let message = refused("trust_implementation", main);
    assert_eq!(
        message,
        wanted("`main` reaches `ui.measure` through `impl Display for Widget.display` in `ui`")
    );
}

// [PKG-11]
#[test]
fn foreign_code_in_a_closure_in_a_value_needs_trust() {
    let main = "fn main() -> Unit does IO {\n  let painter = ui.painter()\n  \
                let paint = painter.paint\n  paint(\"x\")\n}\n";
    let message = refused("trust_closure", main);
    assert_eq!(
        message,
        wanted("`main` reaches `ui.draw` through `ui.painter`")
    );
}

// [PKG-11], [PRG-04]
#[test]
fn foreign_code_in_a_top_level_value_needs_trust() {
    let main = "import std/core/console\n\nfn main() -> Unit does Console { Console.print_line(\"${ui.size}\") }\n";
    let message = refused("trust_value", main);
    assert_eq!(
        message,
        wanted("`main` reaches `ui.measure` through `ui.size`")
    );
}

// [PKG-11], [MOD-03]
#[test]
fn foreign_code_that_only_a_test_reaches_needs_trust_only_for_tests() {
    let folder = shop(
        "trust_only_tests",
        "import std/core/console\n\nfn main() -> Unit does Console { Console.print_line(ui.html(\"hi\")) }\n",
    );
    let shop = folder.join("shop");
    let test =
        "import ui\n\ntest \"measures\" { assert(\"${ui.widget(\"ab\")}\" == \"widget 2\") }\n";
    fs::write(shop.join("src/main_test.ast"), test).unwrap();
    let built = program::asterion(&["build", shop.to_str().unwrap()]);
    assert!(built.status.success(), "{built:?}");
    let tested = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(tested.status.code(), Some(1));
    assert_eq!(String::from_utf8(tested.stdout).unwrap(), "");
    let errors = String::from_utf8(tested.stderr).unwrap();
    let errors = errors.replace(&format!("{}/", folder.display()), "");
    let way = "the test \"measures\" in `main_test` reaches `ui.measure` through `impl Display for \
               Widget.display` in `ui`";
    assert_eq!(errors, wanted(way));
    let trusting = format!(
        "{}\n[trust]\nforeign = [\"ui\"]\n",
        helpers::page_manifest("shop", &["ui"])
    );
    fs::write(shop.join("asterion.toml"), trusting).unwrap();
    let tested = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(
        String::from_utf8(tested.stdout).unwrap(),
        "page.js loaded\nok main_test: measures\n1 of 1 tests passed\n"
    );
    // The entry that `asterion test` needs is no mistake for `asterion build`.
    let built = program::asterion(&["build", shop.to_str().unwrap()]);
    let errors = String::from_utf8(built.stderr).unwrap();
    let errors = errors.replace(&format!("{}/", folder.display()), "");
    assert_eq!(
        errors,
        "wrote shop/dist/main.js\nthe program uses Console\n"
    );
    assert!(built.status.success());
}

// [PKG-11]
#[test]
fn foreign_code_of_a_dependency_of_a_dependency_needs_trust_when_it_is_reached() {
    let pages = "import std/foreign with IO\nimport ui\n\n\
                 pub fn first() -> Unit does IO { ui.show(\"first\") }\n\n\
                 pub fn plain() -> String { ui.html(\"plain\") }\n";
    let files = |main: &str| {
        let main = format!("{}{main}", imports(main, "pages"));
        helpers::folder_with(
            "trust_indirect_reached",
            &[
                (
                    "shop/asterion.toml",
                    &helpers::page_manifest("shop", &["pages"]),
                ),
                ("shop/src/main.ast", &main),
                (
                    "pages/asterion.toml",
                    &helpers::page_manifest("pages", &["ui"]),
                ),
                ("pages/src/lib.ast", pages),
                ("ui/asterion.toml", &helpers::page_manifest("ui", &[])),
                ("ui/src/lib.ast", UI),
                ("ui/src/page.js", PAGE),
            ],
        )
    };
    let folder = files(
        "import std/core/console\n\nfn main() -> Unit does Console { Console.print_line(pages.plain()) }\n",
    );
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "<p>plain</p>\n");
    let folder = files("fn main() -> Unit does IO { pages.first() }\n");
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.code, Some(1));
    let errors = outcome
        .errors
        .replace(&format!("{}/", folder.display()), "");
    assert_eq!(
        errors,
        wanted("`main` reaches `ui.draw` through `pages.first`, then `ui.show`")
    );
    // The program lists it, not `pages`, which only passes it on.
    let trusting = format!(
        "{}\n[trust]\nforeign = [\"ui\"]\n",
        helpers::page_manifest("shop", &["pages"])
    );
    fs::write(folder.join("shop/asterion.toml"), trusting).unwrap();
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "page.js loaded\nui: first\n");
}

// [PKG-12]
#[test]
fn audit_says_whether_main_reaches_foreign_code() {
    let audit = |name: &str, main: &str| {
        let folder = shop(name, main);
        let output = program::asterion(&["audit", folder.join("shop").to_str().unwrap()]);
        let errors = String::from_utf8(output.stderr).unwrap();
        let errors = errors.replace(&format!("{}/", folder.display()), "");
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
            errors,
        )
    };
    let (code, output, errors) = audit(
        "trust_audit_unused",
        "import std/core/console\n\nfn main() -> Unit does Console { Console.print_line(ui.html(\"hi\")) }\n",
    );
    assert_eq!(errors, "");
    assert_eq!(code, Some(0));
    assert_eq!(
        output,
        "the program uses Console\n\
         ui  uses IO, and has `extern` declarations, and is not trusted\n    \
         `main` reaches none of them\n"
    );
    let (code, output, errors) = audit(
        "trust_audit_used",
        "fn main() -> Unit does IO { ui.show(\"x\") }\n",
    );
    assert_eq!(errors, wanted("`main` reaches `ui.draw` through `ui.show`"));
    assert_eq!(code, Some(1));
    assert_eq!(
        output,
        "the program uses IO\n\
         ui  uses IO, and has `extern` declarations, and is not trusted\n    \
         `main` reaches `ui.draw` through `ui.show`\n"
    );
}

// [PKG-12]
#[test]
fn audit_follows_a_library_without_main_from_every_public_function() {
    let plain = "import ui\n\npub fn plain() -> String { ui.html(\"plain\") }\n";
    let page = "import std/foreign with IO\nimport ui\n\n\
                pub fn plain() -> String { ui.html(\"plain\") }\n\
                pub fn page() -> Unit does IO { ui.show(\"page\") }\n";
    let trusted = format!(
        "{}\n[trust]\nforeign = [\"ui\"]\n",
        helpers::page_manifest("shop", &["ui"])
    );
    let folder = helpers::folder_with(
        "trust_audit_library",
        &[
            (
                "shop/asterion.toml",
                &helpers::page_manifest("shop", &["ui"]),
            ),
            ("shop/src/lib.ast", plain),
            ("ui/asterion.toml", &helpers::page_manifest("ui", &[])),
            ("ui/src/lib.ast", UI),
            ("ui/src/page.js", PAGE),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ui  uses IO, and has `extern` declarations, and is not trusted\n    \
         from every public function: none reaches them\n"
    );
    fs::write(shop.join("src/lib.ast"), page).unwrap();
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    let way = "from every public function: `lib.page` reaches `ui.draw` through `ui.show`";
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr)
            .unwrap()
            .replace(&format!("{}/", folder.display()), ""),
        wanted(way)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ui  uses IO, and has `extern` declarations, and is not trusted\n    \
         from every public function: `lib.page` reaches `ui.draw` through `ui.show`\n"
    );
    fs::write(shop.join("asterion.toml"), trusted).unwrap();
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ui  uses IO, and has `extern` declarations\n    \
         from every public function: `lib.page` reaches `ui.draw` through `ui.show`\n"
    );
}

// [PKG-12]
#[test]
fn audit_with_tests_lists_what_only_tests_reach() {
    let folder = shop(
        "trust_audit_tests",
        "import std/core/console\n\nfn main() -> Unit does Console { Console.print_line(ui.html(\"hi\")) }\n",
    );
    let shop = folder.join("shop");
    let test =
        "import ui\n\ntest \"measures\" { assert(\"${ui.widget(\"ab\")}\" == \"widget 2\") }\n";
    fs::write(shop.join("src/main_test.ast"), test).unwrap();
    let test_way = "the test \"measures\" in `main_test` reaches `ui.measure` through \
                    `impl Display for Widget.display` in `ui`";
    let output = program::asterion(&["audit", "--tests", shop.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr)
            .unwrap()
            .replace(&format!("{}/", folder.display()), ""),
        wanted(test_way)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "the program uses Console\n\
         ui  uses IO, and has `extern` declarations, and is not trusted\n    \
         `main` reaches none of them\n    \
         only tests reach:\n      \
         the test \"measures\" in `main_test` reaches `ui.measure` through `impl Display for \
         Widget.display` in `ui`\n"
    );
    let main = "import std/foreign with IO\nimport ui\n\n\
                fn main() -> Unit does IO { ui.show(\"hi\") }\n";
    fs::write(shop.join("src/main.ast"), main).unwrap();
    let trusting = format!(
        "{}\n[trust]\nforeign = [\"ui\"]\n",
        helpers::page_manifest("shop", &["ui"])
    );
    fs::write(shop.join("asterion.toml"), trusting).unwrap();
    let output = program::asterion(&["audit", "--tests", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "the program uses IO\n\
         ui  uses IO, and has `extern` declarations\n    \
         `main` reaches `ui.draw` through `ui.show`\n    \
         only tests reach:\n      \
         the test \"measures\" in `main_test` reaches `ui.measure` through `impl Display for \
         Widget.display` in `ui`\n"
    );
}

// [PKG-11]
#[test]
fn a_library_without_main_counts_all_foreign_code() {
    let lib = "import ui\n\npub fn page() -> String { ui.html(\"page\") }\n";
    let test = "import lib\n\ntest \"writes\" { assert(lib.page() == \"<p>page</p>\") }\n";
    let folder = helpers::folder_with(
        "trust_library",
        &[
            (
                "shop/asterion.toml",
                &helpers::page_manifest("shop", &["ui"]),
            ),
            ("shop/src/lib.ast", lib),
            ("shop/src/lib_test.ast", test),
            ("ui/asterion.toml", &helpers::page_manifest("ui", &[])),
            ("ui/src/lib.ast", UI),
            ("ui/src/page.js", PAGE),
        ],
    );
    let shop = folder.join("shop");
    // Its tests do not reach the foreign code.
    let tested = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(tested.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(tested.stdout).unwrap(),
        "ok lib_test: writes\n1 of 1 tests passed\n"
    );
    // Built on its own, it has nothing to start from.
    let built = program::asterion(&["build", shop.to_str().unwrap()]);
    assert_eq!(built.status.code(), Some(1));
    let errors = String::from_utf8(built.stderr).unwrap();
    let errors = errors.replace(&format!("{}/", folder.display()), "");
    assert_eq!(
        errors,
        "shop/asterion.toml: the dependency `ui` has `extern` declarations (in `ui`), which can \
         do what no effect shows. To allow that, add it to `foreign` under `[trust]`\n"
    );
}
