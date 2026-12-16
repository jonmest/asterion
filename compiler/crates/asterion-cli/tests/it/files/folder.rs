//! Folders for tests.

use std::fs;
use std::path::PathBuf;

/// An empty folder for one test, with a folder `src` in it.
pub(crate) fn empty(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(folder.join("src")).unwrap();
    folder
}
