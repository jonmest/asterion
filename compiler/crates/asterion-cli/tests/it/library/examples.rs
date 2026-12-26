//! The examples in the comments of the standard library, which are programs that others copy.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use asterion_doc::examples;

use crate::commands;
use crate::files::folder;

/// How many tests share the examples: one program with all of them takes too long to build.
const PARTS: usize = 4;

// [CMD-05]
#[test]
fn the_examples_of_the_standard_library_pass_as_tests_1_of_4() {
    examples_pass(0);
}

// [CMD-05]
#[test]
fn the_examples_of_the_standard_library_pass_as_tests_2_of_4() {
    examples_pass(1);
}

// [CMD-05]
#[test]
fn the_examples_of_the_standard_library_pass_as_tests_3_of_4() {
    examples_pass(2);
}

// [CMD-05]
#[test]
fn the_examples_of_the_standard_library_pass_as_tests_4_of_4() {
    examples_pass(3);
}

/// An empty package with this name.
fn package(name: &str) -> PathBuf {
    let folder = folder::empty(name);
    let text = "[package]\nname = \"examples\"\n";
    folder::write(&folder.join("asterion.toml"), text);
    folder
}

/// Each example of the library: the name of a file for it, and its text as the comment of a module.
fn all_examples() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (module, text) in asterion_compile::library() {
        let lines: Vec<_> = text.lines().collect();
        for example in examples::find(text) {
            let code = lines.get(example.lines.clone()).unwrap();
            let mut comment = String::from("/// ```ml\n");
            for line in code {
                writeln!(comment, "{}", line.trim_start()).unwrap();
            }
            comment.push_str("/// ```\n\n");
            let module = module.replace('/', "_");
            let line = example.lines.start + 1;
            found.push((format!("{module}_{line}.ast"), comment));
        }
    }
    found
}

/// Runs every fourth example, beginning with the one at `part`.
fn examples_pass(part: usize) {
    let folder = package(&format!("library_examples_{part}"));
    // Its test needs a server, which not everybody has. The tests of `services/postgres` run such ones.
    let with_server = package(&format!("library_examples_with_server_{part}"));
    let mut count = 0;
    let mut count_with_server = 0;
    let all = all_examples();
    for (name, comment) in all.iter().skip(part).step_by(PARTS) {
        let needs_server = ["postgres.in_test(", "redis.in_test"]
            .iter()
            .any(|call| comment.contains(call));
        let place = if needs_server { &with_server } else { &folder };
        folder::write(&place.join("src").join(name), comment);
        count += usize::from(!needs_server);
        count_with_server += usize::from(needs_server);
    }
    assert!(count > 0);
    says(&folder, "test", "");
    if count_with_server > 0 {
        let files = if count_with_server == 1 {
            "file"
        } else {
            "files"
        };
        let errors = format!("no problems in {count_with_server} {files}\n");
        says(&with_server, "check", &errors);
    }
}

/// Runs a command in `folder` that has to end well, with these messages.
fn says(folder: &Path, command: &str, errors: &str) {
    let outcome = commands::asterion(&[command], folder);
    let said = format!("{}{}", outcome.errors, outcome.output);
    assert_eq!(outcome.code, Some(0), "{said}");
    assert_eq!(outcome.errors, errors, "{said}");
}
