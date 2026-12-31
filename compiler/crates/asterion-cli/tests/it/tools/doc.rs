//! `asterion doc`, and the examples in comments.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::commands::{self, Outcome};
use crate::files::folder;
use crate::program;

/// A workspace with the packages `money` and `shop`, which uses it.
fn workspace(name: &str) -> PathBuf {
    let folder = folder::empty(name);
    let workspace = "[workspace]\npackages = [\"money\", \"shop\"]\n";
    folder::write(&folder.join("asterion.toml"), workspace);
    let money = "/// Amounts of money.\n\n/// An amount in cents.\npub opaque type Cents = i64 \
                 deriving (Eq, Debug)\n\n/// Makes an amount.\npub fn cents(count: i64) -> Cents \
                 { Cents(count) }\n\nfn hidden() -> Unit {}\n";
    let shop = "/// What is in the cart.\n\nimport money/all (Cents)\n\n\
                /// The total of `prices`, a value of `Cents` <each>.\n///\n\
                /// ```ml\n/// import money/all\n/// import shop/cart\n///\n\
                /// assert(cart.total([all.cents(1)]) == all.cents(1))\n/// ```\n\
                pub fn total(prices: Array[Cents]) -> Cents { prices[0] }\n";
    for (package, more, file, text) in [
        ("money", "", "all.ast", money),
        (
            "shop",
            "\n[dependencies]\nmoney = { path = \"../money\" }\n",
            "cart.ast",
            shop,
        ),
    ] {
        folder::create(&folder.join(package).join("src"));
        let manifest = format!("[package]\nname = \"{package}\"\n{more}");
        folder::write(&folder.join(package).join("asterion.toml"), &manifest);
        folder::write(&folder.join(package).join("src").join(file), text);
    }
    folder
}

fn doc(folder: &Path, arguments: &[&str]) -> Outcome {
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("doc")
        .args(arguments)
        .current_dir(folder)
        .output();
    commands::outcome(&output.unwrap())
}

// [CMD-06]
#[test]
fn a_name_is_shown_with_its_code_and_its_comment() {
    let folder = workspace("doc_names").join("shop");
    let total = "shop/cart\n\nfn total(prices: Array[Cents]) -> Cents\n\n\
                 The total of `prices`, a value of `Cents` <each>.\n\n\
                 \x20   import money/all\n\x20   import shop/cart\n\n\
                 \x20   assert(cart.total([all.cents(1)]) == all.cents(1))\n";
    for name in ["cart.total", "shop/cart.total", "total"] {
        assert_eq!(doc(&folder, &[name]).output, total, "{name}");
    }
    let cents = doc(&folder, &["Cents"]);
    let expected =
        "money/all\n\npub opaque type Cents\n\nAn amount in cents.\n\nTraits: Eq, Debug\n";
    assert_eq!(cents.output, expected);
}

// [CMD-06]
#[test]
fn names_of_the_library_are_shown() {
    let folder = workspace("doc_library").join("shop");
    let module = doc(&folder, &["std/system/uuid"]);
    assert!(
        module.output.starts_with("std/system/uuid\n"),
        "{}",
        module.output
    );
    let operation = doc(&folder, &["Files.move"]).output;
    assert!(
        operation.contains("fn move(from: String, to: String) -> Unit"),
        "{operation}"
    );
    // [MOD-32]
    let deleted = doc(&folder, &["Files.delete"]).output;
    assert!(
        deleted.contains("fn remove(path: String) -> Unit"),
        "{deleted}"
    );
    let dropped = doc(&folder, &["drop"]).output;
    assert!(dropped.starts_with("Array.skip") && dropped.contains("\nString.skip"));
    // The types that are built into the language have the text of their module.
    // [TYP-105]
    for (name, about) in [
        ("Array", "Values in a row"),
        ("String", "A text: a row of `Char`"),
        ("Char", "A character of Unicode"),
    ] {
        let page = doc(&folder, &[name]).output;
        assert!(page.contains(about), "{page}");
    }
    let several = doc(&folder, &["map"]).output;
    assert!(several.starts_with("Iter.map") && several.contains("\nOption.map"));
}

// [CMD-06], [TYP-73], [TYP-104]
#[test]
fn functions_of_numbers_and_of_traits_are_found() {
    let folder = workspace("doc_numbers");
    let round = doc(&folder, &["f64.round"]).output;
    let expected = "prelude, trait Float\n\nfn round(self, places: usize = 0) -> Self\n";
    assert!(round.starts_with(expected), "{round}");
    let sum = doc(&folder, &["Array.sum"]).output;
    assert!(sum.starts_with("prelude, trait Iter\n\nfn sum["), "{sum}");
    // The functions of numbers are those of traits.
    let whole = doc(&folder, &["i32"]).output;
    assert!(
        whole.contains("Integer") && whole.contains("Numeric"),
        "{whole}"
    );
    let hidden = doc(&folder, &["Numeric"]).output;
    assert!(!hidden.contains("_to_i32_at"), "{hidden}");
}

// [CMD-06]
#[test]
fn modules_are_listed_and_words_are_searched_for() {
    let folder = workspace("doc_search");
    let modules = doc(&folder, &[]).output;
    let lines = modules.lines().take(3);
    let lines: Vec<_> = lines.filter_map(|line| line.split_once("  ")).collect();
    let [money, cart, (prelude, _)] = *lines else {
        panic!("{modules}");
    };
    assert_eq!(
        (money.0, money.1.trim()),
        ("money/all", "Amounts of money.")
    );
    assert_eq!(
        (cart.0, cart.1.trim()),
        ("shop/cart", "What is in the cart.")
    );
    assert_eq!(prelude, "prelude");
    let words = doc(&folder, &["total", "of", "prices"]);
    assert_eq!(words.code, Some(0));
    assert!(
        words
            .errors
            .starts_with("nothing is called `total of prices`")
    );
    assert!(
        words.output.starts_with("shop/cart\n\nfn total"),
        "{}",
        words.output
    );
    let nothing = doc(&folder, &["zebra stripes"]);
    assert_eq!((nothing.code, &*nothing.output), (Some(1), ""));
}

// [CMD-06]
#[test]
fn the_website_has_links_and_shows_text_as_it_is() {
    let folder = workspace("doc_website");
    let outcome = doc(&folder, &["--html"]);
    assert_eq!(outcome.errors, "wrote dist/doc/index.html\n");
    let read =
        |file: &str| String::from_utf8(folder::read(&folder.join("dist/doc").join(file))).unwrap();
    let cart = read("shop/cart.html");
    for part in [
        "<h1>shop/cart</h1>",
        "<section id=\"total\">",
        "<a href=\"../money/all.html#Cents\">Cents</a>",
        "&lt;each&gt;",
        "href=\"../style.css\"",
    ] {
        assert!(cart.contains(part), "{part}: {cart}");
    }
    let addresses = ["src=\"http", "href=\"http", "url("];
    for file in ["shop/cart.html", "index.html", "style.css"] {
        let text = read(file);
        assert!(
            !addresses.iter().any(|address| text.contains(address)),
            "{file}"
        );
    }
    let search = "[\"cart.total\", \"shop/cart.html#total\", \"The total of `prices`, a value of";
    assert!(read("search.js").contains(search));
}

// [CMD-05]
#[test]
fn examples_run_as_tests_and_their_mistakes_are_shown_in_the_comment() {
    let folder = workspace("doc_examples").join("shop");
    let tested = commands::asterion(&["test"], &folder);
    let expected = "ok cart: example of `total`\n1 of 1 tests passed\n";
    assert_eq!((&*tested.output, &*tested.errors), (expected, ""));

    let file = folder.join("src/cart.ast");
    let text = String::from_utf8(folder::read(&file)).unwrap();
    folder::write(&file, &text.replace("== all.cents(1)", "== all.cents(2)"));
    let failed = commands::asterion(&["test"], &folder);
    assert_eq!(failed.code, Some(1));
    assert!(
        failed.output.contains("  src/cart.ast:11: assert("),
        "{}",
        failed.output
    );

    folder::write(&file, &text.replace("cart.total([", "cart.totl(["));
    let wrong = commands::asterion(&["check"], &folder);
    assert_eq!(wrong.code, Some(1));
    let line =
        "\n11 | /// assert(cart.totl([all.cents(1)]) == all.cents(1))\n   |                 ^^^^\n";
    assert!(wrong.errors.contains(line), "{}", wrong.errors);
    let built = commands::asterion(&["api", "describe"], &folder);
    assert_eq!(
        built.code,
        Some(0),
        "examples are no part of the program: {}",
        built.errors
    );
}

// [CMD-06], [ARC-22]
#[test]
fn a_rule_is_shown_by_its_id() {
    let output = program::asterion(&["doc", "mode-41"]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success());
    assert!(
        text.starts_with("MODE-41\n\nFunctions as arguments"),
        "{text}"
    );
}

// [CMD-06], [ARC-22]
#[test]
fn a_rule_comes_after_a_wrong_and_a_right_program() {
    let output = program::asterion(&["doc", "EFF-06"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let start = "EFF-06\n\nThe Type Does Not Say What the Function Does\nWrong:\n\n```ml\n";
    assert!(text.starts_with(start), "{text}");
    let (example, rule) = text.split_once("\n\nThe rule:\n").unwrap();
    assert!(
        example.contains("does Console, Fail[NumberError] {"),
        "{text}"
    );
    assert!(rule.contains("SHALL NOT"), "{text}");
    assert!(!text.contains("<!--"), "{text}");
}

// [CMD-06], [ARC-22]
#[test]
fn an_unknown_rule_is_no_name_either() {
    let output = program::asterion(&["doc", "MODE-999"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("nothing is called `MODE-999`")
    );
}

// [CMD-06], [PRG-05]
#[test]
fn who_reads_only_the_first_lines_gets_no_message() {
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    let command = command.arg("doc").stdout(Stdio::piped());
    let mut child = command.stderr(Stdio::piped()).spawn().unwrap();
    drop(child.stdout.take());
    let ended = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ended.stderr), "");
    assert_eq!(ended.status.code(), Some(141));
}
