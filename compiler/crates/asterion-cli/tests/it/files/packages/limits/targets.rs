//! What a package is for, and what its targets do not have (PKG-03).

use std::fs;
use std::path::Path;

use crate::files::packages::helpers;
use crate::files::packages::{dev, lsp};
use crate::program;

/// What a command gives: whether it went well, and what it wrote.
struct Said {
    is_good: bool,
    output: String,
    errors: String,
}

/// Runs `asterion` with `arguments` for `folder`.
fn asterion(arguments: &[&str], folder: &Path) -> Said {
    let path = folder.to_str().unwrap();
    let mut all = arguments.to_vec();
    all.push(path);
    let output = program::asterion(&all);
    Said {
        is_good: output.status.success(),
        output: String::from_utf8(output.stdout).unwrap(),
        errors: String::from_utf8(output.stderr).unwrap().replace(path, "."),
    }
}

const FILES: &str = "import std/system/files with Files\n\n\
                     fn main() -> Unit does Console, Files {\n  \
                     print_line(\"${Files.info(\"none\").is_ok()}\")\n}\n";

const PLAIN: &str = "fn main() -> Unit does Console { print_line(\"plain\") }\n\n\
                     test \"one\" { assert(1 == 1) }\n";

const BOTH: &str = "[package]\nname = \"ui\"\ntargets = [\"native\", \"browser\"]\n";

// [PKG-03]
#[test]
fn a_program_is_native_unless_its_package_is_for_the_browser() {
    let folder = helpers::folder_with(
        "targets_programs",
        &[
            ("service/asterion.toml", &helpers::manifest("service", &[])),
            ("service/src/main.ast", FILES),
            ("page/asterion.toml", &helpers::page_manifest("page", &[])),
            ("page/src/main.ast", PLAIN),
        ],
    );
    let (service, page) = (folder.join("service"), folder.join("page"));
    assert_eq!(asterion(&["run"], &service).output, "false\n");
    assert!(asterion(&["build"], &service).is_good);
    assert!(service.join("dist/service").is_file());
    assert_eq!(asterion(&["run"], &page).output, "plain\n");
    assert!(asterion(&["build"], &page).is_good);
    assert!(page.join("dist/main.js").is_file());

    // The other target is an error where the program needs what it does not have.
    let refused = asterion(&["build", "--target", "browser"], &service);
    let expected = "error[PKG-03]: `std/system/files` works only in native programs, and this module is \
                    for the browser\n --> ./src/main.ast:1:1\n";
    assert!(!refused.is_good);
    assert!(refused.errors.starts_with(expected), "{}", refused.errors);
    let refused = asterion(&["run", "--target", "native"], &page);
    assert!(!refused.is_good);
    assert_eq!(
        refused.errors,
        ".: `main` of this package is only for the browser, and a native program needs `targets = \
         [\"native\"]` under `[package]` in its `asterion.toml`\n"
    );
}

// [PKG-03]
#[test]
fn a_library_works_everywhere_unless_it_says_otherwise() {
    let library = "import std/system/files with Files\n\n\
                   pub fn there(path: String) -> Bool does Files { Files.info(path).is_ok() }\n\n\
                   test \"two\" { assert(1 + 1 == 2) }\n";
    let folder = helpers::folder_with(
        "targets_library",
        &[
            ("disk/asterion.toml", &helpers::manifest("disk", &[])),
            ("disk/src/lib.ast", library),
        ],
    );
    let disk = folder.join("disk");
    let refused = asterion(&["test"], &disk);
    assert!(!refused.is_good);
    for part in [
        "`std/system/files` works only in native programs, and this module is for native programs and the \
         browser",
        "if this package is only for native programs, write `targets = [\"native\"]`",
    ] {
        assert!(refused.errors.contains(part), "{}", refused.errors);
    }
    let native = "[package]\nname = \"disk\"\ntargets = [\"native\"]\n";
    fs::write(disk.join("asterion.toml"), native).unwrap();
    let tested = asterion(&["test"], &disk);
    assert_eq!(tested.errors, "");
    assert_eq!(tested.output, "ok lib: two\n1 of 1 tests passed\n");
}

// [PKG-03]
#[test]
fn modules_for_the_browser_are_left_out_of_native_programs() {
    let screen = "import std/foreign with IO\nimport words\n\n\
                  extern \"js\" from \"./screen.js\" { fn show(text: String) -> Unit does IO }\n\n\
                  pub fn run() -> Unit does IO { show(words.one()) }\n\n\
                  test \"in a page\" { assert(words.one() == \"one\") }\n";
    let words =
        "pub fn one() -> String { \"one\" }\n\ntest \"anywhere\" { assert(one() == \"one\") }\n";
    let service = "import ui/words\n\nfn main() -> Unit does Console { print_line(words.one()) }\n";
    let both = format!("{BOTH}browser_modules = [\"screen\"]\n");
    let folder = helpers::folder_with(
        "targets_parts",
        &[
            ("ui/asterion.toml", &both),
            ("ui/src/screen.ast", screen),
            (
                "ui/src/screen.js",
                "export const show = (text) => console.log(text);\n",
            ),
            ("ui/src/words.ast", words),
            (
                "service/asterion.toml",
                &helpers::manifest("service", &["ui"]),
            ),
            ("service/src/main.ast", service),
        ],
    );
    let (ui, service) = (folder.join("ui"), folder.join("service"));
    assert_eq!(asterion(&["run"], &service).output, "one\n");
    let native = asterion(&["test"], &ui);
    assert_eq!(native.errors, "");
    assert_eq!(native.output, "ok words: anywhere\n1 of 1 tests passed\n");
    let browser = asterion(&["test", "--target", "browser"], &ui);
    assert_eq!(browser.errors, "");
    assert_eq!(
        browser.output,
        "ok screen: in a page\nok words: anywhere\n2 of 2 tests passed\n"
    );
    // A native program cannot import the part for the browser.
    let page = "import ui/screen\nimport std/foreign with IO\n\nfn main() -> Unit does IO { screen.run() }\n";
    fs::write(service.join("src/main.ast"), page).unwrap();
    let refused = asterion(&["run"], &service);
    let expected = "error[PKG-03]: `ui/screen` works only in the browser, and this module is for \
                    native programs\n --> ./src/main.ast:1:1\n";
    assert!(refused.errors.starts_with(expected), "{}", refused.errors);
    // Without the line, the part has to work everywhere.
    fs::write(ui.join("asterion.toml"), BOTH).unwrap();
    let refused = asterion(&["test"], &ui);
    let advice =
        "if only this module is for the browser, add \"screen\" to `browser_modules` there";
    assert!(refused.errors.contains(advice), "{}", refused.errors);
}

// [PKG-03]
#[test]
fn a_target_that_does_not_exist_is_an_error() {
    let toml = "[package]\nname = \"shop\"\ntargets = [\"node\"]\n";
    let problem = helpers::problem(
        "targets_node",
        &[("shop/asterion.toml", toml), ("shop/src/main.ast", PLAIN)],
    );
    let expected = "error[PKG-03]: Node is not a target: a service is a native program. `targets` is \
                    `[\"native\"]`, `[\"browser\"]`, or `[\"native\", \"browser\"]`\n --> \
                    shop/asterion.toml:3:1\n";
    assert!(problem.starts_with(expected), "{problem}");
}

// [PKG-03], [PKG-22]
#[test]
fn a_page_that_becomes_a_native_program_needs_another_asterion_dev() {
    let folder = helpers::folder_with(
        "targets_dev",
        &[
            ("shop/asterion.toml", &helpers::page_manifest("shop", &[])),
            ("shop/src/main.ast", PLAIN),
        ],
    );
    let shop = folder.join("shop");
    let dev = dev::helpers::start(&shop, &[]);
    fs::write(shop.join("asterion.toml"), helpers::manifest("shop", &[])).unwrap();
    for expected in [
        "`main` of this package is only for native programs, and a page needs `targets = \
         [\"browser\"]`",
        "Or end this `asterion dev`, and start another one, which runs the program",
    ] {
        assert!(dev.prints(expected), "{}", dev.printed());
    }
}

// [PKG-22]
#[test]
fn a_page_whose_file_cannot_be_read_says_what_is_wrong_with_the_file() {
    let page = helpers::page_manifest("shop", &[]);
    let folder = helpers::folder_with(
        "targets_dev_broken",
        &[("shop/asterion.toml", &page), ("shop/src/main.ast", PLAIN)],
    );
    let shop = folder.join("shop");
    let dev = dev::helpers::start(&shop, &[]);
    fs::write(shop.join("asterion.toml"), format!("{page}name = \n")).unwrap();
    assert!(dev.prints("asterion.toml:"), "{}", dev.printed());
    assert!(
        !dev.printed().contains("only for native programs"),
        "{}",
        dev.printed()
    );
}

// [PKG-30]
#[test]
fn a_mistake_in_an_app_is_told_by_check_as_well() {
    let app = "[workspace]\npackages = [\"page\", \"service\"]\n\n[app]\npage = \"page\"\n\
               service = \"service\"\naddress = \"ADDRESS\"\nfiles = \"FILES\"\n";
    let page = "import std/web/page with View\n\nfn main() -> Unit does View {}\n";
    let folder = helpers::folder_with(
        "app_check",
        &[
            ("asterion.toml", app),
            ("page/asterion.toml", &helpers::manifest("page", &[])),
            ("page/src/main.ast", page),
            ("service/asterion.toml", &helpers::manifest("service", &[])),
            ("service/src/main.ast", FILES),
        ],
    );
    for (from, to, expected) in [
        ("service = \"service\"\n", "", "`[app]` needs `service`"),
        (
            "page = \"page\"",
            "pgae = \"page\"",
            "`pgae` is not a key of `[app]`",
        ),
        (
            "\"FILES\"",
            "\"ADDRESS\"",
            "`ADDRESS` is both `address` and `files`",
        ),
    ] {
        fs::write(folder.join("asterion.toml"), app.replace(from, to)).unwrap();
        for at in [folder.clone(), folder.join("page")] {
            let checked = asterion(&["check"], &at);
            assert!(checked.errors.contains(expected), "{}", checked.errors);
            assert!(!checked.errors.contains("PKG-03"), "{}", checked.errors);
        }
    }
}

// [PKG-03], [PKG-30]
#[test]
fn the_page_of_an_app_is_for_the_browser_without_a_line_about_it() {
    let app = "[workspace]\npackages = [\"page\", \"service\"]\n\n[app]\npage = \"page\"\n\
               service = \"service\"\naddress = \"ADDRESS\"\nfiles = \"FILES\"\n";
    let folder = helpers::folder_with(
        "targets_app",
        &[
            ("asterion.toml", app),
            ("page/asterion.toml", &helpers::manifest("page", &[])),
            ("page/src/main.ast", FILES),
            ("service/asterion.toml", &helpers::manifest("service", &[])),
            ("service/src/main.ast", FILES),
        ],
    );
    assert_eq!(
        asterion(&["run"], &folder.join("service")).output,
        "false\n"
    );
    let refused = asterion(&["run"], &folder.join("page"));
    let expected = "error[PKG-03]: `std/system/files` works only in native programs, and this module is \
                    for the browser\n";
    assert!(refused.errors.starts_with(expected), "{}", refused.errors);
}

// [PKG-03], [PKG-24]
#[test]
fn an_editor_shows_what_a_target_does_not_have() {
    let folder = helpers::folder_with(
        "targets_editor",
        &[
            ("page/asterion.toml", &helpers::page_manifest("page", &[])),
            ("page/src/main.ast", FILES),
        ],
    );
    let mut server = lsp::Server::start();
    server.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#);
    server.receive_with(r#""id":1"#);
    server.send(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);
    server.send(&lsp::opened(&folder.join("page/src/main.ast"), FILES));
    let found = server.receive_with("publishDiagnostics");
    assert!(found.contains(r#""code":"PKG-03""#), "{found}");
    assert!(
        found.contains("`std/system/files` works only in native programs"),
        "{found}"
    );
}
