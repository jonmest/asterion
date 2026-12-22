//! `std/objects` with each of its storages (PRG-68). What the client sends to a server and how it
//! reads the answers is tested in `tests/conformance/`, without a server.

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::folder;

/// Builds the program next to this file in a folder of its own, and gives its path.
fn built(name: &str) -> PathBuf {
    let folder = folder::empty(name);
    let source = include_str!("objects/story/main.ast");
    folder::write(&folder.join("src/main.ast"), source);
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native", folder.to_str().unwrap()])
        .env_remove("ASTERION_RUNTIME")
        .output()
        .unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problem}");
    folder.join("dist/main")
}

/// What the program prints, with some variables of the environment.
fn story(program: &Path, variables: &[(&str, &OsStr)]) -> String {
    let output = Command::new(program)
        .env_remove("OBJECTS_FOLDER")
        .env_remove("OBJECTS_ADDRESS")
        .envs(variables.iter().copied())
        .output()
        .unwrap();
    let problem = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{problem}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

const EXPECTED: &str = include_str!("objects/story/printed.txt");

// [PRG-68]
#[test]
fn a_storage_in_memory_does_everything() {
    assert_eq!(story(&built("objects_story"), &[]), EXPECTED);
}

// [PRG-68]
#[test]
fn a_folder_does_the_same_as_the_memory() {
    let program = built("objects_story_in_a_folder");
    let folder = folder::empty("objects_folder").join("data");
    let variables = [("OBJECTS_FOLDER", folder.as_os_str())];
    assert_eq!(story(&program, &variables), EXPECTED);
}

/// Runs only when `ASTERION_TEST_OBJECTS` holds the address of a server, such as a `MinIO` for tests,
/// with the other variables that `options_from_env` of `std/objects/server` reads. Everything whose
/// key starts with `story/` is removed from the bucket.
// [PRG-68]
#[test]
fn a_real_server_does_the_same_if_there_is_one() {
    if let Some(address) = env::var_os("ASTERION_TEST_OBJECTS") {
        let program = built("objects_story_on_a_server");
        assert_eq!(story(&program, &[("OBJECTS_ADDRESS", &address)]), EXPECTED);
    }
}
