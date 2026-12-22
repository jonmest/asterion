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

/// The path of the file of a module from `tests/conformance`: `lib.ast` in its folder if it is an
/// index, as `modules/shapes` is (MOD-01). `None` if there is none.
pub(super) fn file_of(name: &str) -> Option<String> {
    let files = [format!("{name}.ast"), format!("{name}/lib.ast")];
    files.into_iter().find(|file| root().join(file).is_file())
}

/// The files of `folder` that are not programs, such as the JavaScript that programs import.
fn other_files(folder: &str) -> Vec<PathBuf> {
    let files = fs::read_dir(root().join(folder)).unwrap();
    let paths = files.map(|file| file.unwrap().path());
    paths
        .filter(|path| path.is_file())
        .filter(|path| path.extension().is_none_or(|extension| extension != "ast"))
        .collect()
}

/// The names that the file `name` imports and that are files of `tests/conformance`, and the index of
/// its folder.
fn imports(name: &str) -> Vec<String> {
    let text = fs::read_to_string(root().join(file_of(name).unwrap())).unwrap();
    let imported = text.lines().filter_map(|line| {
        let line = line.strip_prefix("pub(pkg) ").unwrap_or(line);
        let line = line.strip_prefix("pub ").unwrap_or(line);
        line.strip_prefix("import ")
    });
    let paths = imported.filter_map(|rest| rest.split_whitespace().next());
    let files = paths.filter(|path| file_of(path).is_some());
    // The functions of the types of a part can be behind the index of its folder.
    let folder = name.rsplit_once('/').map(|(folder, _)| folder);
    let index = folder.filter(|folder| root().join(folder).join("lib.ast").is_file());
    files.chain(index).map(str::to_owned).collect()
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
        let file = file_of(name).unwrap();
        let copy = package.join(&file);
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::copy(root().join(file), copy).unwrap();
    }
    let folders = names.iter().filter_map(|name| name.split_once('/'));
    for (folder, _) in folders {
        for other in other_files(folder) {
            let copy = package.join(folder).join(other.file_name().unwrap());
            fs::write(copy, fs::read(other).unwrap()).unwrap();
        }
    }
}
