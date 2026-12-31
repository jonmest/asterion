//! Which package a command is about, from every folder and for every file (PKG-32).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::commands::{self, Outcome};
use crate::files::folder;
use crate::tools::lines;

/// The packages `money` and `shop`, which uses it, next to each other. No workspace lists them.
fn packages(name: &str) -> PathBuf {
    let folder = folder::empty(name);
    for inside in ["money/src", "shop/src", "shop/docs"] {
        folder::create(&folder.join(inside));
    }
    let write = |file: &str, text: &str| folder::write(&folder.join(file), text);
    write("money/asterion.toml", "[package]\nname = \"money\"\n");
    let money = "pub fn cents(count: i32) -> String { \"${count} cents\" }\n\n\
                 test \"money\" { assert(cents(1) == \"1 cents\") }\n";
    write("money/src/lib.ast", money);
    write(
        "shop/asterion.toml",
        "[package]\nname = \"shop\"\n\n[dependencies]\nmoney = { path = \"../money\" }\n",
    );
    let main = "import cart\n\nfn main() { print_line(cart.total()) }\n\n\
                test \"main\" { assert(cart.total() == \"2 cents\") }\n";
    write("shop/src/main.ast", main);
    let cart = "import money\n\npub fn total() -> String { money.cents(2) }\n\n\
                test \"a total\" { assert(total() == \"2 cents\") }\n";
    write("shop/src/cart.ast", cart);
    folder
}

/// Runs `asterion` in `folder`.
fn asterion(folder: &Path, arguments: &[&str]) -> Outcome {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    let output = command.args(arguments).current_dir(folder).output();
    commands::outcome(&output.unwrap())
}

// [PKG-32]
#[test]
fn a_command_finds_its_package_from_every_folder_in_it() {
    let folder = packages("places_inside");
    for inside in ["shop", "shop/src", "shop/docs"] {
        let ran = asterion(&folder.join(inside), &["run"]);
        assert_eq!((&*ran.output, &*ran.errors), ("2 cents\n", ""), "{inside}");
    }
    let built = asterion(&folder.join("shop/src"), &["build"]);
    assert_eq!(built.code, Some(0), "{}", built.errors);
    assert!(built.errors.starts_with("wrote ../dist/shop\n"));
    assert!(folder.join("shop/dist/shop").is_file());
    assert!(!folder.join("shop/src/dist").exists());

    let named = asterion(&folder, &["check", "shop/src"]);
    assert_eq!(named.errors, "no problems in 2 files\n");
    let shown = asterion(&folder.join("shop/docs"), &["doc", "cart.total"]);
    assert!(shown.output.starts_with("shop/cart\n\nfn total"));
}

// [PKG-32], [CMD-04]
#[test]
fn lines_can_import_the_modules_of_the_package_around_the_folder() {
    let folder = packages("places_lines");
    let lines = "import cart\nprint_line(cart.total())\n";
    let ran = lines::run(&folder.join("shop/src"), lines, &[]);
    assert_eq!((&*ran.output, &*ran.errors), ("2 cents\n", ""));
}

// [PKG-32], [MOD-22]
#[test]
fn a_file_stands_for_its_package_and_only_its_tests_run() {
    let folder = packages("places_file");
    let tested = asterion(&folder, &["test", "shop/src/cart.ast"]);
    let expected = "ok cart: a total\n1 of 1 tests passed\n";
    assert_eq!((&*tested.output, &*tested.errors), (expected, ""));
    let other = asterion(
        &folder,
        &[
            "test",
            "shop/src/cart.ast",
            "--only",
            "main",
            "--target",
            "browser",
        ],
    );
    let expected = "no test of shop/src/cart.ast has `main` in its name or in the name of its \
                    module\n";
    assert_eq!((other.code, &*other.errors), (Some(1), expected));

    let ran = asterion(&folder, &["run", "shop/src/main.ast"]);
    assert_eq!(ran.output, "2 cents\n");
    let module = asterion(&folder, &["run", "shop/src/cart.ast"]);
    let expected = "error: shop/src/cart.ast is only a module of the package in shop: write the \
                    folder instead, because a program starts in `src/main.ast`\n";
    assert_eq!((module.code, &*module.errors), (Some(1), expected));
}

// [PKG-32]
#[test]
fn packages_below_a_folder_are_named_and_not_mixed() {
    let folder = packages("places_below");
    let expected = "error: this folder is not a package and not inside of one, but it contains the \
                    packages `money/`, `shop/`: write the folder of one of them, or list them in a \
                    workspace (PKG-04)\n";
    for command in ["test", "run", "check", "build"] {
        let outcome = asterion(&folder, &[command]);
        assert_eq!((outcome.code, &*outcome.errors), (Some(1), expected));
    }
    let around = asterion(folder.parent().unwrap(), &["test", "places_below"]);
    let named = "error: places_below is not a package and not inside of one, but it contains the \
                 packages `places_below/money/`, `places_below/shop/`: ";
    assert!(around.errors.starts_with(named), "{}", around.errors);

    // The documentation of the library needs no package.
    let doc = asterion(&folder, &["doc", "Option"]);
    assert_eq!(doc.code, Some(0), "{}", doc.errors);
}

// [PKG-15]
#[test]
fn an_update_says_how_a_folder_is_written_and_when_there_is_nothing_to_do() {
    let folder = packages("places_update");
    let named = asterion(&folder, &["update", "shop"]);
    let expected = "`shop` is a folder and not a dependency: for the program in this folder, write \
                    `asterion update ./shop`\n";
    assert_eq!((named.code, &*named.errors), (Some(2), expected));
    let updated = asterion(&folder, &["update", "./shop"]);
    assert_eq!((updated.code, &*updated.errors), (Some(0), ""));
    let expected = "there are no packages from Git here, so nothing can be updated\n";
    assert_eq!(updated.output, expected);
}

// [PKG-32], [PKG-01]
#[test]
fn a_folder_without_a_package_says_how_to_make_one() {
    let folder = folder::empty("places_nothing");
    let ran = asterion(&folder, &["run"]);
    let expected = "./src: there are no `.ast` files here, and there is no `asterion.toml` here or \
                    above: `asterion new` makes a package\n";
    assert_eq!((ran.code, &*ran.errors), (Some(1), expected));
}

// [MOD-22], [PKG-04]
#[test]
fn a_text_that_no_test_has_fails_only_if_no_package_has_it() {
    let folder = packages("places_only");
    let nowhere = asterion(&folder.join("shop"), &["test", "--only", "nothere"]);
    let expected = "no test has `nothere` in its name or in the name of its module\n";
    assert_eq!((nowhere.code, &*nowhere.errors), (Some(1), expected));
    assert_eq!(nowhere.output, "");

    let workspace = "[workspace]\npackages = [\"money\", \"shop\"]\n";
    folder::write(&folder.join("asterion.toml"), workspace);
    for (text, found) in [
        ("lib: money", "money"),
        ("a total", "shop"),
        ("nothere", ""),
    ] {
        let tested = asterion(&folder, &["test", "--only", text]);
        let code = i32::from(found.is_empty());
        assert_eq!(tested.code, Some(code), "{text}: {}", tested.errors);
        let passed = tested.output.matches("1 of 1 tests passed").count();
        assert_eq!(passed, usize::from(!found.is_empty()), "{}", tested.output);
    }
}
