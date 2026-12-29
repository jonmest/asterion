//! `asterion fmt`.

use std::fs;

use crate::files::folder;
use crate::program;

const UNTIDY: &str = "fn f()->Unit{}\n";
const TIDY: &str = "fn f() -> Unit {}\n";

// [ARC-24], [LEX-02]
#[test]
fn folders_are_formatted() {
    let folder = folder::empty("write");
    let (untidy, tidy) = (folder.join("src/a.ast"), folder.join("b.ast"));
    fs::write(&untidy, UNTIDY).unwrap();
    fs::write(&tidy, TIDY).unwrap();
    fs::write(folder.join("notes.txt"), UNTIDY).unwrap();

    let output = program::asterion(&["fmt", folder.to_str().unwrap()]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "1 of 2 files formatted\n"
    );
    assert_eq!(fs::read_to_string(untidy).unwrap(), TIDY);
    assert_eq!(
        fs::read_to_string(folder.join("notes.txt")).unwrap(),
        UNTIDY
    );
    assert_eq!(
        fs::read_dir(folder.join("src")).unwrap().count(),
        1,
        "nothing is left behind"
    );
}

#[test]
fn check_changes_nothing() {
    let folder = folder::empty("check");
    let file = folder.join("a.ast");
    fs::write(&file, UNTIDY).unwrap();
    let check = || {
        program::asterion(&["fmt", "--check", file.to_str().unwrap()])
            .status
            .code()
    };
    assert_eq!(check(), Some(1));
    assert_eq!(fs::read_to_string(&file).unwrap(), UNTIDY);
    fs::write(&file, TIDY).unwrap();
    assert_eq!(check(), Some(0));
}

// [LEX-01], [GRM-21]
#[test]
fn broken_files_are_reported_and_left_alone() {
    let folder = folder::empty("broken");
    fs::write(folder.join("a.ast"), "fn f( -> Unit {}\n").unwrap();
    fs::write(folder.join("b.ast"), b"// \xff\n").unwrap();
    fs::write(folder.join("c.ast"), UNTIDY).unwrap();

    let output = program::asterion(&["fmt", folder.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(errors.contains("a.ast:1:7"), "{errors}");
    assert!(errors.contains("LEX-01"), "{errors}");
    assert!(errors.contains("b.ast:1:4"), "{errors}");
    assert_eq!(
        fs::read_to_string(folder.join("c.ast")).unwrap(),
        TIDY,
        "others still work"
    );
}

#[test]
fn missing_files_are_reported() {
    let output = program::asterion(&["fmt", "no/such/file.ast"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .starts_with("no/such/file.ast: ")
    );
}

#[test]
fn a_file_that_is_only_for_reading_is_left_alone() {
    let folder = folder::empty("only_for_reading");
    let file = folder.join("a.ast");
    fs::write(&file, UNTIDY).unwrap();
    let mut permissions = fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions).unwrap();
    fs::write(folder.join("b.ast"), UNTIDY).unwrap();

    let output = program::asterion(&["fmt", folder.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(
        errors.contains("a.ast: this file is only for reading, so it was left alone\n"),
        "{errors}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), UNTIDY);
    assert_eq!(fs::read_to_string(folder.join("b.ast")).unwrap(), TIDY);
}
