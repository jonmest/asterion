//! What is done with paths: describing, listing, creating, and removing files and folders.

use std::ffi::OsString;
use std::fs;
use std::time::UNIX_EPOCH;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::problems::{self, Call, Failed, FileProblem};
use crate::results;

/// Runs work with a path on a thread for work that blocks, and makes its answer. A failure names
/// `path`.
pub(super) fn with_path<T: Send + 'static>(
    path: &str,
    work: impl FnOnce(&str) -> Result<T, FileProblem> + Send + 'static,
    make: impl FnOnce(T) -> u64,
) -> Pair {
    let path = path.to_owned();
    let named = move || work(&path).map_err(|problem| Failed { path, problem });
    problems::wait(named, make)
}

/// The name of something in a folder as text. No path leads to a name that is not UTF-8, so it is
/// a failure and not a text that looks like it.
pub(super) fn name_of(name: OsString) -> Result<String, FileProblem> {
    name.into_string().map_err(|name| {
        let name = name.to_string_lossy();
        FileProblem::Other(format!("a name in it is not UTF-8: `{name}`"))
    })
}

/// A call of the system with one path.
pub(super) fn call<'path>(name: &'static str, path: &'path str) -> Call<'path> {
    Call {
        name,
        path: Some(path),
        to: None,
    }
}

/// What kind of thing a path is.
enum Kind {
    Folder,
    File,
    Other,
}

/// What is known about a file or folder.
struct Found {
    size: u64,
    changed: i64,
    kind: Kind,
    is_link: bool,
}

/// `Files.info(path)`.
#[must_use]
pub fn info(path: u64) -> Pair {
    let work = |path: &str| {
        let found = fs::metadata(path).map_err(|error| problems::of(&error, call("stat", path)))?;
        let link = fs::symlink_metadata(path)
            .map_err(|error| problems::of(&error, call("lstat", path)))?;
        let changed = found.modified().ok().and_then(|time| {
            let since = time.duration_since(UNIX_EPOCH).ok()?;
            i64::try_from(since.as_millis()).ok()
        });
        let kind = if found.is_dir() {
            Kind::Folder
        } else if found.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        Ok(Found {
            size: found.len(),
            changed: changed.unwrap_or(0),
            kind,
            is_link: link.file_type().is_symlink(),
        })
    };
    with_path(&text::string(path), work, |found| {
        let fields = [
            found.size,
            found.changed.cast_unsigned(),
            u64::from(matches!(found.kind, Kind::Folder)),
            u64::from(matches!(found.kind, Kind::File)),
            u64::from(found.is_link),
        ];
        results::ok_object(values::fields(0, &fields, 0))
    })
}

/// `Files.list(path)`: the names in a folder, in the order of `Ord` for `String`.
#[must_use]
pub fn list(path: u64) -> Pair {
    let work = |path: &str| {
        let found = fs::metadata(path).map_err(|error| problems::of(&error, call("stat", path)))?;
        if !found.is_dir() {
            return Err(FileProblem::Other("it is not a folder".to_owned()));
        }
        let entries =
            fs::read_dir(path).map_err(|error| problems::of(&error, call("scandir", path)))?;
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| problems::of(&error, call("scandir", path)))?;
            names.push(name_of(entry.file_name())?);
        }
        names.sort();
        Ok(names)
    };
    with_path(&text::string(path), work, |names| {
        let names: Vec<u64> = names.iter().map(|name| text::new(name)).collect();
        results::ok_object(values::object_array(&names))
    })
}

/// `Files.create_folder(path)`, with the folders above it that are missing.
#[must_use]
pub fn create_folder(path: u64) -> Pair {
    let work = |path: &str| {
        fs::create_dir_all(path).map_err(|error| problems::of(&error, call("mkdir", path)))
    };
    with_path(&text::string(path), work, |()| results::ok_number(0))
}

/// `Files.remove(path)`: a file, or a folder that is empty.
#[must_use]
pub fn remove(path: u64) -> Pair {
    let work = |path: &str| {
        let found = fs::symlink_metadata(path)
            .map_err(|error| problems::of(&error, call("lstat", path)))?;
        if found.is_dir() {
            fs::remove_dir(path).map_err(|error| problems::of(&error, call("rmdir", path)))
        } else {
            fs::remove_file(path).map_err(|error| problems::of(&error, call("unlink", path)))
        }
    };
    with_path(&text::string(path), work, |()| results::ok_number(0))
}
