//! The standard library itself, as somebody works on it.

use std::fs;
use std::path::{Path, PathBuf};

use crate::commands;
use crate::files::folder;

/// The library in this repository.
fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../stdlib/src")
}

fn copy(from: &Path, to: &Path) {
    folder::create(to);
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            folder::write(&target, &fs::read_to_string(entry.path()).unwrap());
        }
    }
}

// [CMD-01], [PKG-24]
#[test]
fn a_file_of_the_standard_library_is_checked_as_a_part_of_it() {
    // It has `extern` declarations that only the library can have.
    let crypto = library().join("crypto.ast");
    let one = commands::asterion(&["check"], &crypto);
    assert_eq!(one.code, Some(0), "{}", one.errors);
    assert_eq!(one.errors, "no problems in 1 file\n");
    let all = commands::asterion(&["check"], &library());
    assert_eq!(all.code, Some(0), "{}", all.errors);
    assert!(!all.errors.contains("error"), "{}", all.errors);
}

// [CMD-01], [PKG-24]
#[test]
fn a_mistake_in_the_standard_library_is_found_where_it_is() {
    let folder = folder::empty("library_mistake").join("src");
    copy(&library(), &folder);
    let path = folder.join("path.ast");
    let text = fs::read_to_string(&path).unwrap();
    folder::write(&path, &text.replacen("pub fn join(", "pub fn joined(", 1));
    let user = commands::asterion(&["check"], &folder.join("files.ast"));
    assert_eq!(user.code, Some(1));
    assert!(
        user.errors.contains("`path` does not declare `join`"),
        "{}",
        user.errors
    );
    let other = commands::asterion(&["check"], &folder.join("i32.ast"));
    assert_eq!(other.errors, "no problems in 1 file\n");
}

// [PKG-24]
#[test]
fn a_program_with_modules_that_are_called_like_those_of_the_library_is_a_program() {
    let folder = folder::empty("library_names");
    folder::write(
        &folder.join("asterion.toml"),
        "[package]\nname = \"shop\"\n",
    );
    for name in ["prelude", "array", "i32", "string"] {
        folder::write(
            &folder.join(format!("src/{name}.ast")),
            "pub fn one() -> i32 { 1 }\n",
        );
    }
    let main = "fn main() -> Unit does Console { print_line(\"a\") }\n";
    folder::write(&folder.join("src/main.ast"), main);
    let checked = commands::asterion(&["check"], &folder.join("src/main.ast"));
    assert_eq!(checked.errors, "no problems in 1 file\n");
}
