//! Runs a program on both targets, each in a folder of its own, and compares what they print.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Writes a package with `source` as its `main.ast` into a new folder, with a folder `work` to run
/// it in.
pub(crate) fn package(name: &str, source: &str) -> PathBuf {
    let place = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if place.exists() {
        fs::remove_dir_all(&place).unwrap();
    }
    fs::create_dir_all(place.join("src")).unwrap();
    fs::create_dir_all(place.join("work")).unwrap();
    fs::write(
        place.join("asterion.toml"),
        format!("[package]\nname = \"{name}\"\n"),
    )
    .unwrap();
    fs::write(place.join("src/main.ast"), source).unwrap();
    place
}

/// How closely the runtime library checks the objects: as `ASTERION_CHECK_OBJECTS` says, or at the
/// end at least.
fn check_objects() -> String {
    env::var("ASTERION_CHECK_OBJECTS").unwrap_or_else(|_| "1".to_owned())
}

/// Runs the package with `asterion run`, and the arguments after `target`, in its folder `work`.
pub(crate) fn run(place: &Path, target: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("run")
        .args(target)
        .arg(place)
        .current_dir(place.join("work"))
        .env("ASTERION_CHECK_OBJECTS", check_objects())
        .output()
        .unwrap()
}

/// Runs `source` on JavaScript and on the native target, and checks that both print the same and
/// end the same. Gives back what they printed.
pub(crate) fn same_on_both(name: &str, source: &str) -> String {
    let javascript = run(&package(&format!("{name}_javascript"), source), &[]);
    let native = run(
        &package(&format!("{name}_native"), source),
        &["--target", "native"],
    );
    let printed = |output: &Output| String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(
        javascript.status.success(),
        "{}",
        String::from_utf8_lossy(&javascript.stderr)
    );
    assert_eq!(
        (printed(&native), native.status.code()),
        (printed(&javascript), javascript.status.code()),
        "{}",
        String::from_utf8_lossy(&native.stderr)
    );
    printed(&native)
}
