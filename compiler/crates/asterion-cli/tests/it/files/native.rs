//! Runs the conformance programs that the native target can compile on both targets, and compares
//! what they print and how they end (decision 0029). The runtime library counts the objects, so a
//! program that leaves one alive fails. Needs the runtime library next to `asterion`: `just
//! runtime` puts it there.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use crate::program;

/// The files in `tests/native.txt`.
fn listed(root: &Path) -> Vec<PathBuf> {
    let list = fs::read_to_string(root.join("native.txt")).unwrap();
    let lines = list.lines().map(str::trim);
    let files = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    files
        .map(|file| root.join("conformance").join(file))
        .collect()
}

/// What is different when the program at `path` runs on the native target, if anything.
fn difference(path: &Path) -> Option<String> {
    let path = path.to_str().unwrap();
    let expected = program::asterion(&["test", path]);
    let native = program::asterion(&["test", "--target", "native", path]);
    let printed =
        |output: &std::process::Output| String::from_utf8_lossy(&output.stdout).into_owned();
    if printed(&native) == printed(&expected) && native.status.code() == expected.status.code() {
        return None;
    }
    Some(format!(
        "{path}\n--- JavaScript ({:?})\n{}--- native ({:?})\n{}{}",
        expected.status.code(),
        printed(&expected),
        native.status.code(),
        printed(&native),
        String::from_utf8_lossy(&native.stderr),
    ))
}

#[test]
fn native_programs_do_what_javascript_does() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests");
    let files = listed(&root);
    assert!(!files.is_empty());
    let chunks: Vec<_> = files.chunks(files.len().div_ceil(8)).collect();
    let differences: Vec<String> = thread::scope(|scope| {
        let running: Vec<_> = chunks
            .iter()
            .map(|chunk| {
                scope.spawn(|| {
                    chunk
                        .iter()
                        .filter_map(|file| difference(file))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        running
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
            .collect()
    });
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}
