//! `asterion check`.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::commands::{self, Outcome};
use crate::files::folder;
use crate::program;

/// A package with a mistake in one file and a warning in another one.
fn wrong(name: &str) -> PathBuf {
    let folder = folder::empty(name);
    folder::write(
        &folder.join("asterion.toml"),
        "[package]\nname = \"shop\"\n",
    );
    let main = "import cart\nimport std/core/list\n\n\
                fn main() -> Unit does Console { print_line(\"${cart.total(1)}\") }\n";
    folder::write(&folder.join("src/main.ast"), main);
    let cart =
        "pub fn total(price: i32) -> i32 { price }\n\ntest \"total\" { assert(totl(1) == 1) }\n";
    folder::write(&folder.join("src/cart.ast"), cart);
    folder
}

fn check(path: &Path, more: &[&str]) -> Outcome {
    commands::asterion(&[&["check"], more].concat(), path)
}

// [CMD-01]
#[test]
fn errors_and_warnings_of_programs_and_tests_are_shown_and_nothing_is_built() {
    let folder = wrong("check_wrong");
    let all = check(&folder, &[]);
    assert_eq!((all.code, &*all.output), (Some(1), ""));
    assert!(all.errors.contains("cart.ast:3:23"), "{}", all.errors);
    assert!(all.errors.contains("`list` is imported but not used"));
    assert!(all.errors.ends_with("\n1 error and 1 warning in 2 files\n"));
    assert!(!folder.join("dist").exists());

    // A file of a package is a part of it.
    let main = check(&folder.join("src/main.ast"), &[]);
    assert_eq!(main.code, Some(0), "{}", main.errors);
    assert!(main.errors.ends_with("\n1 warning in 1 file\n"));
    assert!(!main.errors.contains("cart.ast"), "{}", main.errors);
    let denied = check(&folder.join("src/main.ast"), &["--deny-warnings"]);
    assert_eq!(denied.code, Some(1));

    let cart = "pub fn total(price: i32) -> i32 { price }\n";
    folder::write(&folder.join("src/cart.ast"), cart);
    assert_eq!(check(&folder, &[]).code, Some(0));
}

// [CMD-01]
#[test]
fn a_file_of_no_package_is_the_program() {
    let file = folder::empty("check_file").join("report.ast");
    folder::write(&file, "fn main(all: i32) -> Unit {}\n");
    let outcome = check(&file, &[]);
    assert_eq!(outcome.code, Some(1));
    let message = "`main` cannot have parameters";
    assert!(outcome.errors.contains(message), "{}", outcome.errors);
}

// [CMD-01], [PKG-04]
#[test]
fn a_problem_of_a_package_that_others_use_is_shown_once() {
    let folder = folder::empty("check_workspace");
    let workspace = "[workspace]\npackages = [\"prices\", \"shop\"]\n";
    folder::write(&folder.join("asterion.toml"), workspace);
    for (name, more, code) in [
        (
            "prices",
            "",
            "import std/core/list\n\npub fn price() -> i32 { 1 }\n",
        ),
        (
            "shop",
            "\n[dependencies]\nprices = { path = \"../prices\" }\n",
            "import prices/all\n\npub fn total() -> i32 { all.price() }\n",
        ),
    ] {
        folder::create(&folder.join(name).join("src"));
        let manifest = format!("[package]\nname = \"{name}\"\n{more}");
        folder::write(&folder.join(name).join("asterion.toml"), &manifest);
        folder::write(&folder.join(name).join("src/all.ast"), code);
    }
    let outcome = check(&folder, &[]);
    assert_eq!(outcome.code, Some(0), "{}", outcome.errors);
    assert_eq!(
        outcome.errors.matches("is imported but not used").count(),
        1
    );
    assert!(outcome.errors.ends_with("\n1 warning in 2 files\n"));

    let prices = folder.join("prices/src/all.ast");
    folder::write(&prices, "pub fn price() -> i32 { true }\n");
    for command in ["test", "build", "audit"] {
        let outcome = commands::asterion(&[command], &folder);
        assert_eq!(outcome.code, Some(1), "{command}");
        let count = outcome.errors.matches("error[TYP-15]").count();
        assert_eq!(count, 1, "{command}: {}", outcome.errors);
        let said = "shop: this uses a package with the errors above\n";
        assert!(
            outcome.errors.contains(said),
            "{command}: {}",
            outcome.errors
        );
    }
}

// [CMD-01]
#[test]
fn other_programs_read_the_problems_as_lines_of_json() {
    let folder = wrong("check_json");
    let outcome = check(&folder, &["--json"]);
    assert_eq!(outcome.code, Some(1));
    let lines: Vec<_> = outcome.output.lines().collect();
    let [cart, main] = *lines else {
        panic!("{}", outcome.output);
    };
    for part in [
        "\"severity\":\"error\"",
        "\"rule\":\"MOD-24\"",
        "\"line\":3",
        "\"column\":23",
    ] {
        assert!(cart.contains(part), "{cart}");
    }
    assert!(main.contains("\"severity\":\"warning\""), "{main}");
    assert_eq!(outcome.errors, "1 error and 1 warning in 2 files\n");
}

// [CMD-01]
#[test]
fn a_mistake_in_the_file_of_the_package_fails_the_check() {
    let folder = folder::empty("check_manifest");
    folder::write(&folder.join("asterion.toml"), "[package]\nnme = \"a\"\n");
    folder::write(&folder.join("src/main.ast"), "fn main() -> Unit {}\n");
    let outcome = check(&folder, &[]);
    assert_eq!(outcome.code, Some(1));
    assert!(outcome.errors.contains("nme"), "{}", outcome.errors);
    let missing = program::asterion(&["check", folder.join("missing").to_str().unwrap()]);
    assert_eq!(missing.status.code(), Some(1));
}

/// The commands of `asterion` in the file for GitHub in the documents.
fn commands_on_a_server() -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let page = String::from_utf8(folder::read(&root.join("docs/7-tools.md"))).unwrap();
    let lines = page.lines();
    let commands = lines.filter_map(|line| line.trim().strip_prefix("- run: asterion "));
    commands.map(str::to_owned).collect()
}

// [CMD-01], [ARC-24]
#[test]
fn a_new_package_passes_the_check_of_a_server_and_a_warning_does_not() {
    let place = folder::empty("check_server");
    let run = |command: &str, folder: &Path| {
        let mut asterion = Command::new(env!("CARGO_BIN_EXE_asterion"));
        let output = asterion
            .args(command.split(' '))
            .current_dir(folder)
            .output();
        commands::outcome(&output.unwrap())
    };
    assert_eq!(run("new shop", &place).code, Some(0));
    let shop = place.join("shop");
    let steps = commands_on_a_server();
    assert_eq!(
        steps,
        ["fmt --check", "check --deny-warnings", "test", "build"]
    );
    for step in &steps {
        let outcome = run(step, &shop);
        assert_eq!(outcome.code, Some(0), "{step}: {}", outcome.errors);
    }
    folder::write(
        &shop.join("src/cart.ast"),
        "import std/core/list\n\npub fn total() -> i32 { 1 }\n",
    );
    let failed = steps.iter().filter(|step| run(step, &shop).code != Some(0));
    assert_eq!(failed.collect::<Vec<_>>(), ["check --deny-warnings"]);
}
