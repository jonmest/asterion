//! Packages of conformance files: a file together with the files that it imports, which both
//! `rules.rs` and `native.rs` run, because a file that imports a sibling module does not compile
//! alone.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// The folder `tests/conformance`.
pub(super) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/conformance")
}

/// The files of `folder` that are not programs, such as the JavaScript that programs import.
fn other_files(folder: &str) -> Vec<PathBuf> {
    let files = fs::read_dir(root().join(folder)).unwrap();
    let paths = files.map(|file| file.unwrap().path());
    paths
        .filter(|path| path.extension().is_none_or(|extension| extension != "ast"))
        .collect()
}

/// The names that the file `name` imports and that are files of `tests/conformance`.
fn imports(name: &str) -> Vec<String> {
    let text = fs::read_to_string(root().join(format!("{name}.ast"))).unwrap();
    let imported = text.lines().filter_map(|line| line.strip_prefix("import "));
    let paths = imported.filter_map(|rest| rest.split_whitespace().next());
    let files = paths.filter(|path| root().join(format!("{path}.ast")).is_file());
    files.map(str::to_owned).collect()
}

/// The names in `part` and the files that they import, and those files import, sorted.
pub(super) fn with_imports(part: &[String]) -> Vec<String> {
    let mut all: BTreeSet<String> = part.iter().cloned().collect();
    let mut open: Vec<String> = part.to_vec();
    while let Some(name) = open.pop() {
        for import in imports(&name) {
            if all.insert(import.clone()) {
                open.push(import);
            }
        }
    }
    all.into_iter().collect()
}

/// Writes the files `names` (`folder/name`) into the new folder `package`, and with them the files
/// that are not programs, from the folders of the names.
pub(super) fn copy_package(package: &Path, names: &[String]) {
    drop(fs::remove_dir_all(package));
    for name in names {
        let copy = package.join(format!("{name}.ast"));
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(root().join(format!("{name}.ast")), copy).unwrap();
    }
    let folders = names.iter().filter_map(|name| name.split_once('/'));
    for (folder, _) in folders {
        for other in other_files(folder) {
            let copy = package.join(folder).join(other.file_name().unwrap());
            fs::write(copy, fs::read(other).unwrap()).unwrap();
        }
    }
}
