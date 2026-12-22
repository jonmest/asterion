//! Test files, trust, and names that modules cannot use.

use std::fs;
use std::path::PathBuf;

use crate::files::packages;
use crate::files::run::run;
use crate::program;

// [MOD-03]
#[test]
fn a_module_in_src_tests_is_an_ordinary_module() {
    let folder = packages::helpers::folder_with(
        "test_files_src_tests",
        &[
            (
                "shop/src/main.ast",
                "import std/console with Console\nimport tests/helper\n\n\
                 fn main() -> Unit does Console { Console.print_line(\"${helper.one()}\") }\n",
            ),
            ("shop/src/tests/helper.ast", "pub fn one() -> i32 { 1 }\n"),
        ],
    );
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "1\n");
    assert_eq!(outcome.code, Some(0));
}

// [MOD-03]
#[test]
fn a_package_cannot_have_tests_both_beside_and_inside_src() {
    let folder = packages::helpers::folder_with(
        "test_files_both_folders",
        &[
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
            ("shop/src/tests/helper.ast", "pub fn one() -> i32 { 1 }\n"),
            ("shop/tests/helper.ast", "pub fn one() -> i32 { 1 }\n"),
        ],
    );
    let shop = folder.join("shop");
    // Without the test files, nothing has the same path.
    let run = program::asterion(&["run", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(run.stderr).unwrap(), "");
    let test = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(test.status.code(), Some(1));
    assert_eq!(String::from_utf8(test.stdout).unwrap(), "");
    let errors = String::from_utf8(test.stderr).unwrap();
    assert!(errors.contains("rename the folder `src/tests`"), "{errors}");
}

// [PKG-11], [PKG-12]
#[test]
fn audit_lists_an_untrusted_foreign_dependency_and_then_fails() {
    let ui = "import std/foreign with IO\n\n\
              extern \"js\" from \"./page.js\" { fn draw(text: String) -> Unit does IO }\n\n\
              pub fn show(text: String) -> Unit does IO { draw(text) }\n";
    let main = "import std/foreign with IO\nimport ui\n\n\
                fn main() -> Unit does IO { ui.show(\"hi\") }\n";
    let folder = packages::helpers::folder_with(
        "test_files_audit_untrusted",
        &[
            (
                "shop/asterion.toml",
                &packages::helpers::page_manifest("shop", &["ui"]),
            ),
            ("shop/src/main.ast", main),
            (
                "ui/asterion.toml",
                &packages::helpers::page_manifest("ui", &[]),
            ),
            ("ui/src/lib.ast", ui),
            ("ui/src/page.js", "export const draw = () => {};\n"),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("ui")
            && stdout.contains("has `extern` declarations")
            && stdout.contains("not trusted"),
        "{stdout}"
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    let wanted = "shop/asterion.toml: the dependency `ui` has `extern` declarations";
    assert!(stderr.contains(wanted), "{stderr}");
}

const DEV_TOML: &str = "[package]\nname = \"shop\"\ntargets = [\"browser\"]\n\n\
                        [dev_dependencies]\nfake = { path = \"../fake\" }\n";

const DEV_MAIN: &str = "import std/console with Console\n\n\
                        fn main() -> Unit does Console { Console.print_line(\"main\") }\n";

const DEV_TEST: &str = "import fake\n\ntest \"uses fake\" { assert(fake.one() == 1) }\n";

const DEV_FAKE: &str = "extern \"js\" from \"./page.js\" { fn now() -> i32 does () }\n\n\
                         pub fn one() -> i32 { now() }\n";

/// A program with a dependency for tests `fake`, which has `extern` declarations.
fn with_foreign_dev_dependency(name: &str) -> PathBuf {
    packages::helpers::folder_with(
        name,
        &[
            ("shop/asterion.toml", DEV_TOML),
            ("shop/src/main.ast", DEV_MAIN),
            ("shop/src/shop_test.ast", DEV_TEST),
            (
                "fake/asterion.toml",
                &packages::helpers::page_manifest("fake", &[]),
            ),
            ("fake/src/lib.ast", DEV_FAKE),
            ("fake/src/page.js", "export const now = () => 1;\n"),
        ],
    )
}

// [PKG-11], [PKG-18]
#[test]
fn a_dependency_for_tests_needs_trust_only_in_tests() {
    let folder = with_foreign_dev_dependency("test_files_dev_trust");
    let shop = folder.join("shop");
    let outcome = run(&shop);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "main\n");
    assert_eq!(outcome.code, Some(0));
    let built = program::asterion(&["build", shop.to_str().unwrap()]);
    let errors = String::from_utf8(built.stderr).unwrap();
    assert!(built.status.success(), "{errors}");
    let tested = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(tested.status.code(), Some(1));
    let errors = String::from_utf8(tested.stderr).unwrap();
    let wanted = "the dependency `fake` has `extern` declarations";
    assert!(errors.contains(wanted), "{errors}");
    fs::write(
        shop.join("asterion.toml"),
        format!("{DEV_TOML}\n[trust]\nforeign = [\"fake\"]\n"),
    )
    .unwrap();
    let tested = program::asterion(&["test", shop.to_str().unwrap()]);
    let errors = String::from_utf8(tested.stderr).unwrap();
    assert!(tested.status.success(), "{errors}");
    assert_eq!(
        String::from_utf8(tested.stdout).unwrap(),
        "ok shop_test: uses fake\n1 of 1 tests passed\n"
    );
}

// [PKG-12], [PKG-18]
#[test]
fn audit_marks_dependencies_for_tests() {
    let folder = with_foreign_dev_dependency("test_files_audit_dev");
    let shop = folder.join("shop");
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr, "");
    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("fake")
            && stdout.contains("has `extern` declarations")
            && stdout.contains("used only by tests"),
        "{stdout}"
    );
}

// [PKG-02]
#[test]
fn a_package_cannot_be_named_underscore() {
    let folder = packages::helpers::folder_with(
        "test_files_underscore_name",
        &[
            ("shop/asterion.toml", "[package]\nname = \"_\"\n"),
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
        ],
    );
    let output = program::asterion(&["run", folder.join("shop").to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("`_` cannot be the name of a package"),
        "{errors}"
    );
}

// [PKG-05]
#[test]
fn a_module_named_std_is_reported() {
    let file = packages::helpers::problem(
        "test_files_std_file",
        &[
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
            ("shop/src/std.ast", "pub fn one() -> i32 { 1 }\n"),
        ],
    );
    assert!(file.contains("error[PKG-05]"), "{file}");
    assert!(file.contains("same name as the standard library"), "{file}");
    let folder = packages::helpers::problem(
        "test_files_std_folder",
        &[
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
            ("shop/src/std/list.ast", "pub fn one() -> i32 { 1 }\n"),
        ],
    );
    assert!(folder.contains("error[PKG-05]"), "{folder}");
    assert!(
        folder.contains("same name as the standard library"),
        "{folder}"
    );
}

// [MOD-03], [PKG-18]
#[test]
fn suggestions_leave_out_test_files_and_dependencies_for_tests() {
    let folder = packages::helpers::folder_with(
        "test_files_suggestions",
        &[
            ("shop/asterion.toml", DEV_TOML),
            (
                "shop/src/main.ast",
                "import order_testt\nimport fakee\n\nfn main() -> Unit {}\n",
            ),
            ("shop/src/order_test.ast", "test \"x\" { assert(true) }\n"),
            (
                "fake/asterion.toml",
                &packages::helpers::page_manifest("fake", &[]),
            ),
            ("fake/src/lib.ast", "pub fn one() -> i32 { 1 }\n"),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("there is no module `order_testt`"),
        "{errors}"
    );
    assert!(errors.contains("there is no module `fakee`"), "{errors}");
    assert!(!errors.contains("did you mean `order_test`"), "{errors}");
    assert!(!errors.contains("did you mean `fake`"), "{errors}");
}

// [MOD-03]
#[test]
fn suggestions_keep_test_files_for_test_files() {
    let folder = packages::helpers::folder_with(
        "test_files_suggestions_for_tests",
        &[
            (
                "shop/src/check_test.ast",
                "import helper_testt\n\ntest \"x\" { assert(true) }\n",
            ),
            ("shop/src/helper_test.ast", "pub fn one() -> i32 { 1 }\n"),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("did you mean `helper_test`"), "{errors}");
}
