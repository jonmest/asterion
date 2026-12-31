//! What a program allows its dependencies: foreign code, and system effects that types show.

use std::fs;
use std::path::PathBuf;

use crate::files::packages::helpers;
use crate::files::run::run;
use crate::program;

/// A dependency `ui` with foreign code, which its functions reach in several ways, and a function
/// that does not reach it.
const UI: &str = "import std/foreign (IO)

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

/// The program `shop` with `main`, which depends on `ui`, and allows it nothing. `main` is the code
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
        "import std/foreign (IO)"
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

/// The message for foreign code that the program reaches on this `way`, such as ``` `main` reaches
/// `ui.draw` through `ui.show` ```.
fn wanted(way: &str) -> String {
    wanted_of("ui", way)
}

/// The same with `dependency` as the only one of the program.
fn wanted_of(dependency: &str, way: &str) -> String {
    let (start, rest) = way.split_once(" reaches ").unwrap();
    let (end, steps) = rest.split_once(" through ").unwrap_or((rest, ""));
    let steps = if steps.is_empty() {
        String::new()
    } else {
        format!(" through {steps}")
    };
    let marks = "^".repeat(dependency.len());
    format!(
        "error[PKG-11]: `{dependency}` uses `IO`, which `allows` in `asterion.toml` does not list
 \
         --> shop/asterion.toml:6:1
  |
6 | {dependency} = {{ path = \"../{dependency}\" }}
  | \
         {marks}
  |
  = note: {end} is foreign code, which can do anything, also what its type \
         does not say, and {start} reaches it{steps}
  = note: if that is right, write \
         `{dependency} = {{ path = \"../{dependency}\", allows = [\"IO\"] }}`
  = see: asterion \
         doc PKG-11

"
    )
}

// [PKG-11], [PKG-19]
#[test]
fn foreign_code_that_the_program_does_not_reach_needs_no_word() {
    let folder = shop(
        "trust_not_reached",
        "fn main() -> Unit does Console { print_line(ui.html(\"hi\")) }\n",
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
fn foreign_code_that_main_calls_has_to_be_allowed() {
    let main = "fn main() -> Unit does IO { ui.draw(\"x\") }\n";
    let message = refused("trust_direct", main);
    assert_eq!(message, wanted("`main` reaches `ui.draw`"));
}

// [PKG-11]
#[test]
fn foreign_code_behind_other_functions_has_to_be_allowed() {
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
fn foreign_code_in_an_implementation_has_to_be_allowed() {
    let main = "fn main() -> Unit does Console { print_line(\"${ui.widget(\"abc\")}\") }\n";
    let message = refused("trust_implementation", main);
    assert_eq!(
        message,
        wanted("`main` reaches `ui.measure` through `impl Display for Widget.display` in `ui`")
    );
}

// [PKG-11]
#[test]
fn foreign_code_in_a_closure_in_a_value_has_to_be_allowed() {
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
fn foreign_code_in_a_top_level_value_has_to_be_allowed() {
    let main = "fn main() -> Unit does Console { print_line(\"${ui.size}\") }\n";
    let message = refused("trust_value", main);
    assert_eq!(
        message,
        wanted("`main` reaches `ui.measure` through `ui.size`")
    );
}

// [PKG-11], [MOD-03]
#[test]
fn foreign_code_that_only_a_test_reaches_has_to_be_allowed_only_for_tests() {
    let folder = shop(
        "trust_only_tests",
        "fn main() -> Unit does Console { print_line(ui.html(\"hi\")) }\n",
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
    let allowing = helpers::allowing(&helpers::page_manifest("shop", &["ui"]), "ui", &["IO"]);
    fs::write(shop.join("asterion.toml"), allowing).unwrap();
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
fn foreign_code_of_a_dependency_of_a_dependency_belongs_to_the_line_that_brings_it() {
    let pages = "import std/foreign (IO)\nimport ui\n\n\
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
    let folder = files("fn main() -> Unit does Console { print_line(pages.plain()) }\n");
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
        wanted_of(
            "pages",
            "`main` reaches `ui.draw` through `pages.first`, then `ui.show`"
        )
    );
    let allowing = helpers::allowing(
        &helpers::page_manifest("shop", &["pages"]),
        "pages",
        &["IO"],
    );
    fs::write(folder.join("shop/asterion.toml"), allowing).unwrap();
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
        "fn main() -> Unit does Console { print_line(ui.html(\"hi\")) }\n",
    );
    assert_eq!(errors, "");
    assert_eq!(code, Some(0));
    assert_eq!(
        output,
        "the program uses Console\n\
         ui  has IO, and `extern` declarations\n"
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
         ui  has IO, and `extern` declarations\n      \
         `IO` is not allowed: `main` reaches the foreign code `ui.draw` through `ui.show`\n"
    );
}

// [PKG-12]
#[test]
fn audit_follows_a_library_without_main_from_every_public_function() {
    let plain = "import ui\n\npub fn plain() -> String { ui.html(\"plain\") }\n";
    let page = "import std/foreign (IO)\nimport ui\n\n\
                pub fn plain() -> String { ui.html(\"plain\") }\n\
                pub fn page() -> Unit does IO { ui.show(\"page\") }\n";
    let allowed = helpers::allowing(&helpers::page_manifest("shop", &["ui"]), "ui", &["IO"]);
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
        "ui  has IO, and `extern` declarations\n"
    );
    fs::write(shop.join("src/lib.ast"), page).unwrap();
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    let way = "`lib.page` reaches `ui.draw` through `ui.show`";
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stderr)
            .unwrap()
            .replace(&format!("{}/", folder.display()), ""),
        wanted(way)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ui  has IO, and `extern` declarations\n      \
         `IO` is not allowed: `lib.page` reaches the foreign code `ui.draw` through `ui.show`\n"
    );
    fs::write(shop.join("asterion.toml"), allowed).unwrap();
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ui  has IO, and `extern` declarations\n      \
         `IO` is allowed: `lib.page` reaches the foreign code `ui.draw` through `ui.show`\n"
    );
}

// [PKG-12]
#[test]
fn audit_with_tests_lists_what_only_tests_reach() {
    let folder = shop(
        "trust_audit_tests",
        "fn main() -> Unit does Console { print_line(ui.html(\"hi\")) }\n",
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
         ui  has IO, and `extern` declarations\n      \
         `IO` is not allowed: the test \"measures\" in `main_test` reaches the foreign code \
         `ui.measure` through `impl Display for \
         Widget.display` in `ui`\n"
    );
    let main = "import std/foreign (IO)\nimport ui\n\n\
                fn main() -> Unit does IO { ui.show(\"hi\") }\n";
    fs::write(shop.join("src/main.ast"), main).unwrap();
    let allowing = helpers::allowing(&helpers::page_manifest("shop", &["ui"]), "ui", &["IO"]);
    fs::write(shop.join("asterion.toml"), allowing).unwrap();
    let output = program::asterion(&["audit", "--tests", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "the program uses IO\n\
         ui  has IO, and `extern` declarations\n      \
         `IO` is allowed: `main` reaches the foreign code `ui.draw` through `ui.show`\n"
    );
}

// [PKG-11]
#[test]
fn a_library_without_main_starts_at_everything_public() {
    let lib = "import ui\n\npub fn page() -> String { ui.html(\"page\") }\n\
               fn hidden() -> i32 { ui.size }\n";
    let folder = helpers::folder_with(
        "allows_library",
        &[
            (
                "shop/asterion.toml",
                &helpers::page_manifest("shop", &["ui"]),
            ),
            ("shop/src/lib.ast", lib),
            ("ui/asterion.toml", &helpers::page_manifest("ui", &[])),
            ("ui/src/lib.ast", UI),
            ("ui/src/page.js", PAGE),
        ],
    );
    let shop = folder.join("shop");
    let errors_of = |code: &str| {
        fs::write(shop.join("src/lib.ast"), code).unwrap();
        let [checked, built] = ["check", "build"].map(|command| {
            let output = program::asterion(&[command, shop.to_str().unwrap()]);
            let errors = String::from_utf8(output.stderr).unwrap();
            errors.replace(&format!("{}/", folder.display()), "")
        });
        let is_wrong = |errors: &str| errors.contains("error[PKG-11]");
        assert_eq!(is_wrong(&checked), is_wrong(&built), "{built}");
        checked
    };
    let checked = errors_of(lib);
    assert!(
        !checked.contains("PKG-11"),
        "`hidden` is not public: {checked}"
    );
    // A public value and a public implementation count as a function does.
    let value = "import ui\n\npub let size: i32 = ui.size\n";
    let way = "`lib.size` reaches `ui.measure` through `ui.size`";
    let checked = errors_of(value);
    assert!(checked.starts_with(&wanted(way)), "{checked}");
    let shown = "import ui\n\npub type Page = { text: String }\n\
                 impl Display for Page { fn display(self) -> String { \"${ui.size}\" } }\n";
    let checked = errors_of(shown);
    assert!(
        checked.starts_with("error[PKG-11]: `ui` uses `IO`"),
        "{checked}"
    );
}
