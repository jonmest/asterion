//! Programs that keep a database in a file (PRG-70). Those that only have one in memory are in
//! `tests/conformance/native`. Needs the start programs next to `asterion`: `just runtime`.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::files::folder;

/// What `sqlite/file/main.ast` prints for a folder.
fn expected(folder: &str) -> String {
    [
        "1 migration",
        "1 is there",
        "0 and still 0",
        "1 while another one writes",
        "92 things",
        "None",
        "None",
        "TimedOut(\"a statement took longer than 500ms\")",
        "TimedOut(\"a statement took longer than 500ms\")",
        "92 things",
        "Conflict(\"another program was changing the database for longer than `wait` (200ms)\")",
        "wal",
        "3 files",
        "[\"copy.db\", \"things.db\"]",
        "93",
        "NotConnected(\"file is not a database\")",
        &format!("NotConnected(\"unable to open database file: {folder}/nowhere/a.db\")"),
        "BadValue(\"the path of the database is empty: write the path of a file\")",
        "BadValue(\"`:memory:` is not a file: write `with sqlite.in_memory` for a database that is \
         only in memory\")",
        "1 note, true",
        "true",
        "BadValue(\"no path can have a zero character\")",
        "1 note, true",
        "",
    ]
    .join("\n")
}

// [PRG-70], [PRG-222]
#[test]
fn programs_that_start_together_with_a_new_file_wait_for_each_other() {
    let folder = folder::empty("sqlite_together");
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/sqlite/together");
    for round in 0..5 {
        let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", "--target", "native"])
            .arg(&program)
            .arg(folder.join(format!("{round}.db")))
            .env_remove("ASTERION_RUNTIME")
            .output()
            .unwrap();
        let failure = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{failure}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "[Ok(()), Ok(()), Ok(())]\n[\"1-shops\", \"2-alone\", \"3-after\"], and 1 row\n"
        );
    }
}

// [PRG-70], [PRG-222]
#[test]
fn a_program_keeps_a_database_in_a_file_that_tasks_and_programs_share() {
    let folder = folder::empty("sqlite_file").join("data");
    fs::create_dir(&folder).unwrap();
    let folder = folder.to_str().unwrap();
    let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/services/sqlite/file");
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args([
            "run",
            "--target",
            "native",
            program.to_str().unwrap(),
            folder,
        ])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let failure = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{failure}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected(folder));
}
