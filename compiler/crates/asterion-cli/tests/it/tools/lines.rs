//! `asterion run -`.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::commands::{self, Outcome};
use crate::files::folder;

/// Runs `text` in `folder`.
pub(super) fn run(folder: &Path, text: &str, more: &[&str]) -> Outcome {
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "-"])
        .args(more)
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    commands::outcome(&child.wait_with_output().unwrap())
}

// [CMD-04]
#[test]
fn lines_run_with_the_effects_that_they_have() {
    let folder = folder::empty("lines_run");
    folder::write(&folder.join("name.txt"), "Ada\n");
    let lines = "import std/system/env with Env\nimport std/system/files with Files\n\n\
                 fn twice(text: String) -> String { \"${text}${text}\" }\n\n\
                 // The name.\n\
                 let name = Files.read_text(\"name.txt\")?.trim()\n\
                 print_line(\"${twice(name)} ${Env.arguments().len()}\")\n";
    let outcome = run(&folder, lines, &["a", "b"]);
    assert_eq!((outcome.code, &*outcome.errors), (Some(0), ""));
    assert_eq!(outcome.output, "AdaAda 2\n");

    let missing = run(
        &folder,
        "import std/system/files\nfiles.read_text(\"no\")\n",
        &[],
    );
    assert_eq!(missing.code, Some(1));
    let whole = "fn main() -> Unit does Console { print_line(\"whole\") }\n";
    assert_eq!(run(&folder, whole, &[]).output, "whole\n");
    let page = run(
        &folder,
        "print_line(\"${1 + 2}\")",
        &["--target", "browser"],
    );
    assert_eq!(page.code, Some(0));
}

// [CMD-04]
#[test]
fn messages_show_lines_as_they_were_written() {
    let folder = folder::empty("lines_messages");
    let outcome = run(&folder, "\nlet a = [1]\nlet b = list.sum(a)\n", &[]);
    let expected = " --> standard input:3:9\n  |\n3 | let b = list.sum(a)\n  |         ^^^^\n";
    assert_eq!(outcome.code, Some(1));
    assert!(outcome.errors.contains(expected), "{}", outcome.errors);

    let panics = run(&folder, "let a = [1]\n\nprint_line(\"${a[4]}\")\n", &[]);
    assert_eq!(panics.code, Some(101));
    assert!(
        panics.errors.contains("standard input:3 in main"),
        "{}",
        panics.errors
    );

    let nothing = run(&folder, "", &[]);
    assert_eq!(nothing.code, Some(1));
    assert!(nothing.errors.contains("there is nothing to run"));
}

// [CMD-04]
#[test]
fn lines_in_the_folder_of_a_package_can_use_its_modules() {
    let folder = folder::empty("lines_package");
    folder::write(
        &folder.join("asterion.toml"),
        "[package]\nname = \"shop\"\n",
    );
    folder::write(&folder.join("src/tea.ast"), "pub fn price() -> i32 { 4 }\n");
    folder::write(
        &folder.join("src/main.ast"),
        "fn main() -> Unit { this is wrong }\n",
    );
    let lines = "import tea\nprint_line(\"${tea.price()}\")\n";
    let outcome = run(&folder, lines, &[]);
    assert_eq!(
        (outcome.code, &*outcome.output),
        (Some(0), "4\n"),
        "{}",
        outcome.errors
    );
    // The files of a folder that is no package are not read.
    let other = run(&folder.join("src"), "print_line(\"alone\")\n", &[]);
    assert_eq!(other.output, "alone\n", "{}", other.errors);
}
