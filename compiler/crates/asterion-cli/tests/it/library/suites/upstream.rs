//! Reading the files of a suite.

use std::fs;
use std::path::{Path, PathBuf};

use crate::files::folder;

/// The folder `tests/suites`.
pub(crate) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/suites")
}

/// The bytes of a file below `tests/suites`.
pub(crate) fn bytes(path: &str) -> Vec<u8> {
    folder::read(&root().join(path))
}

/// The text of a file below `tests/suites`.
pub(crate) fn text(path: &str) -> String {
    String::from_utf8(bytes(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The names of all files below a folder of `tests/suites`, from there, sorted.
pub(crate) fn files(folder: &str) -> Vec<String> {
    let start = root().join(folder);
    let mut waiting = vec![start.clone()];
    let mut names = Vec::new();
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                waiting.push(path);
            } else {
                let name = path.strip_prefix(&start).unwrap();
                names.push(name.to_str().unwrap().to_owned());
            }
        }
    }
    names.sort();
    names
}
