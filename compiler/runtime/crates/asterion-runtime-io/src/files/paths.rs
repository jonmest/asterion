//! What is done with paths: describing, listing, creating, renaming, and removing files and
//! folders.

use std::fs::{self, File};
use std::io;
use std::time::UNIX_EPOCH;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::problems::{self, Call, FileProblem};
use crate::reactor::{self, Work};
use crate::results;

/// Runs work with a path on a thread for work that blocks, and makes its answer. A failure names
/// `path`.
pub(super) fn with_path<T: Send + 'static>(
    path: &str,
    work: impl FnOnce(&str) -> Result<T, FileProblem> + Send + 'static,
    make: impl FnOnce(T) -> u64,
) -> Pair {
    let given = path.to_owned();
    let waited = reactor::wait_blocking(Work::File, move || work(&given));
    results::answer(waited, |result| match result {
        Ok(value) => make(value),
        Err(problem) => results::err(results::error(path, problem.object())),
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
            names.push(entry.file_name().to_string_lossy().into_owned());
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

/// `Files.rename(from, to)`. A failure names `from`. The content of a file is on the disk before the
/// file gets its new name, so that a crash of the machine leaves no empty file there.
#[must_use]
pub fn rename(from: u64, to: u64) -> Pair {
    let to = text::string(to);
    let work = move |from: &str| {
        let renamed = save_content(from).and_then(|()| fs::rename(from, &to));
        let call = Call {
            name: "rename",
            path: Some(from),
            to: Some(&to),
        };
        renamed.map_err(|error| problems::of(&error, call))
    };
    with_path(&text::string(from), work, |()| results::ok_number(0))
}

/// Waits until the content of the file at `path` is on the disk. A folder, a file that cannot be
/// read, and a file system that cannot do this are left as they are.
fn save_content(path: &str) -> io::Result<()> {
    let is_file = fs::symlink_metadata(path).is_ok_and(|found| found.is_file());
    let Some(file) = is_file.then(|| File::open(path).ok()).flatten() else {
        return Ok(());
    };
    match file.sync_data() {
        Err(error)
            if !matches!(
                error.kind(),
                io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
            ) =>
        {
            Err(error)
        }
        Ok(()) | Err(_) => Ok(()),
    }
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
