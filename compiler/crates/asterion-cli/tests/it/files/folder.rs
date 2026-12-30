//! Folders for tests.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

/// An empty folder for one test, with a folder `src` in it.
pub(crate) fn empty(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    fs::create_dir_all(folder.join("src")).unwrap();
    folder
}

/// Copies the files of the folder `from` into `to`, without what a build wrote.
pub(crate) fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        if path.is_dir() && name != "dist" {
            copy(&path, &to.join(name));
        } else if path.is_file() {
            fs::copy(&path, to.join(name)).unwrap();
        }
    }
}

/// The content of a file.
pub(crate) fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap()
}

/// Writes a file.
pub(crate) fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
}

/// Writes a file that is not text.
pub(crate) fn write_bytes(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
}

/// Makes a folder, and those above it.
pub(crate) fn create(path: &Path) {
    fs::create_dir_all(path).unwrap();
}

/// Makes a link at `path` that points to `target`.
pub(crate) fn link(target: &str, path: &Path) {
    symlink(target, path).unwrap();
}

/// Moves a file.
pub(crate) fn rename(from: &Path, to: &Path) {
    fs::rename(from, to).unwrap();
}

/// Removes a file.
pub(crate) fn remove(path: &Path) {
    fs::remove_file(path).unwrap();
}

/// Who may read, write, and run a file, as the last nine bits of its permissions.
pub(crate) fn permissions(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// Whether nothing is in a folder.
pub(crate) fn is_empty(path: &Path) -> bool {
    fs::read_dir(path).unwrap().next().is_none()
}

/// Changes who may read, write, and run a file, or open a folder.
pub(crate) fn set_permissions(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Whether this user can see what is in a folder.
pub(crate) fn can_be_listed(path: &Path) -> bool {
    fs::read_dir(path).is_ok()
}

/// The names of what is in a folder, each with whether it is a folder.
pub(crate) fn entries(path: &Path) -> Vec<(String, bool)> {
    let entries = fs::read_dir(path).unwrap().map(|entry| {
        let entry = entry.unwrap();
        let is_folder = entry.file_type().unwrap().is_dir();
        (entry.file_name().into_string().unwrap(), is_folder)
    });
    entries.collect()
}
