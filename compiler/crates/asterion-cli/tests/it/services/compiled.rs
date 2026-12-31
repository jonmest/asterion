//! Programs that a test runs only with a real server beside it, which most machines do not have, still
//! compile. So a change of the language or the library that they do not have yet is found everywhere.

use std::path::{Path, PathBuf};

use crate::files::folder;
use crate::program::asterion;

/// How many tests share the programs.
const PARTS: usize = 4;

/// The folders with such programs, from that of this crate.
const FOLDERS: [&str; 3] = [
    "../../../packages",
    "tests/it/library/storage",
    "tests/it/services",
];

/// Adds what `asterion check` takes: each package below `path`, and each file with a `main` that is in none.
fn add_programs(path: &Path, found: &mut Vec<PathBuf>) {
    let entries = folder::entries(path);
    let has = |name: &str| entries.iter().any(|(entry, _)| entry == name);
    if has("proto") {
        // A command makes a part of its modules first, and its test runs without a server.
        return;
    }
    let is_package = has("asterion.toml");
    if is_package {
        found.push(path.to_owned());
    }
    for (name, is_folder) in &entries {
        let entry = path.join(name);
        if *is_folder {
            if !is_package || name != "src" {
                add_programs(&entry, found);
            }
        } else if entry
            .extension()
            .is_some_and(|extension| extension == "ast")
        {
            let text = String::from_utf8(folder::read(&entry)).unwrap();
            if text.lines().any(|line| line.starts_with("fn main(")) {
                found.push(entry);
            }
        }
    }
}

/// Checks the programs whose place in the list has this rest.
fn compile(part: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut programs = Vec::new();
    for folder in FOLDERS {
        add_programs(&root.join(folder), &mut programs);
    }
    programs.sort();
    let checks = root.join("../../../packages/dynamodb/checks");
    assert!(
        programs.contains(&checks) && programs.len() > 25,
        "{programs:?}"
    );
    let mut broken = Vec::new();
    for program in programs.iter().skip(part).step_by(PARTS) {
        let output = asterion(&["check", program.to_str().unwrap()]);
        let said = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() || said.contains("warning") {
            broken.push(said.into_owned());
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

// [ARC-21]
#[test]
fn programs_that_need_a_server_compile_without_one() {
    compile(0);
}

// [ARC-21]
#[test]
fn more_programs_that_need_a_server_compile_without_one() {
    compile(1);
}

// [ARC-21]
#[test]
fn still_more_programs_that_need_a_server_compile_without_one() {
    compile(2);
}

// [ARC-21]
#[test]
fn the_last_programs_that_need_a_server_compile_without_one() {
    compile(3);
}
