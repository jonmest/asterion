//! Folders whose module is their `lib.ast`, as files on the disk.

use std::path::PathBuf;
use std::process::Command;

use crate::files::packages::helpers::{self, manifest};
use crate::program;

const PARSER: &str = "/// What a text holds.\n\
    pub(pkg) type Note = { text: String }\n\n\
    pub(pkg) fn parse(text: String) -> Note {\n  \
      if text.is_empty() { panic(\"nothing is there\") }\n  \
      Note { text }\n\
    }\n";

const INDEX: &str = "/// Notes as text.\n\n/// Reading\npub import text/parser (Note, parse)\n";

const SHOP: &str = "import notes/text\n\n\
    fn main() -> Unit does Console {\n  \
      print_line(text.parse(\"tea\").text)\n  \
      print_line(text.parse(\"\").text)\n\
    }\n";

/// The packages `notes` and `shop`, and what is in the file of the module.
fn packages(name: &str, more: &[(&str, &str)]) -> PathBuf {
    let shop = manifest("shop", &["notes"]);
    let notes = manifest("notes", &[]);
    let mut files = vec![
        ("notes/asterion.toml", &*notes),
        ("notes/src/text/lib.ast", INDEX),
        ("notes/src/text/parser.ast", PARSER),
        ("shop/asterion.toml", &shop),
        ("shop/src/main.ast", SHOP),
    ];
    files.extend(more);
    helpers::folder_with(name, &files)
}

// [MOD-01], [MOD-33], [MODE-26]
#[test]
fn a_folder_is_a_module_and_a_panic_says_the_file() {
    let folder = packages("packages_index", &[]);
    let output = program::asterion(&["run", folder.join("shop").to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "tea\n",
        "{errors}"
    );
    assert!(errors.contains("nothing is there"), "{errors}");
    let calls = "\n  src/text/parser.ast:5 in text.parse\n  src/main.ast:5 in main\n";
    assert!(errors.contains(calls), "{errors}");
}

// [MOD-01]
#[test]
fn a_file_beside_the_folder_with_the_same_module_is_an_error() {
    let one = "pub fn one() -> i32 { 1 }\n";
    let folder = packages("packages_index_twice", &[("notes/src/text.ast", one)]);
    let output = program::asterion(&["check", folder.join("notes").to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    let message = "error[MOD-01]: `src/text.ast` and `src/text/lib.ast` are both the module `text`";
    assert!(errors.contains(message), "{errors}");
    assert_eq!(errors.matches("error[").count(), 1, "{errors}");
}

// [MOD-34], [PKG-14]
#[test]
fn a_file_that_becomes_a_folder_changes_nothing_for_others() {
    let folder = packages("packages_index_versions", &[]);
    let whole = PARSER.replace("pub(pkg)", "pub");
    let old = manifest("notes", &[]);
    let before = helpers::folder_with(
        "packages_index_before",
        &[("asterion.toml", &old), ("src/text.ast", &whole)],
    );
    let output = program::asterion(&[
        "publish",
        "--check",
        "--against",
        before.to_str().unwrap(),
        folder.join("notes").to_str().unwrap(),
    ]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "nothing changed for other packages, so it is enough to raise the third number of the \
         version\n"
    );
}

// [MOD-34], [CMD-06]
#[test]
fn the_documentation_has_the_index_and_not_its_parts() {
    let folder = packages("packages_index_doc", &[]);
    let doc = |name: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
        let output = command
            .arg("doc")
            .args(name)
            .current_dir(folder.join("shop"));
        String::from_utf8(output.output().unwrap().stdout).unwrap()
    };
    let modules = doc(&[]);
    assert!(
        modules.contains("\nnotes/text ") || modules.starts_with("notes/text "),
        "{modules}"
    );
    assert!(
        !modules.contains("text/parser") && !modules.contains("std/encoding/yaml/"),
        "{modules}"
    );
    assert_eq!(
        doc(&["notes/text"]),
        "notes/text\n\nNotes as text.\n\nReading\n  Note        What a text holds.\n  Note.parse\n"
    );
    let yaml = doc(&["yaml"]);
    let (reading, writing) = (yaml.find("\nReading\n"), yaml.find("\nWriting\n"));
    assert!(reading.is_some() && reading < writing, "{yaml}");
    assert!(doc(&["yaml.parse"]).starts_with("std/encoding/yaml\n\nfn parse("));
}

// [FFI-01], [MOD-01]
#[test]
fn foreign_code_of_an_index_is_in_its_folder() {
    let screen = "import std/foreign (IO)\n\nextern \"js\" from \"./screen.js\" {\n  \
                  pub(pkg) fn width() -> i32 does IO\n}\n";
    let main = "import std/foreign (IO)\nimport screen\n\n\
                fn main() -> Unit does Console, IO { print_line(\"${screen.width()}\") }\n";
    let folder = helpers::folder_with(
        "packages_index_foreign",
        &[
            ("asterion.toml", &helpers::page_manifest("shop", &[])),
            ("src/main.ast", main),
            ("src/screen/lib.ast", screen),
            (
                "src/screen/screen.js",
                "export function width() { return 80; }\n",
            ),
        ],
    );
    let output = program::asterion(&["run", folder.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "80\n",
        "{errors}"
    );
}
