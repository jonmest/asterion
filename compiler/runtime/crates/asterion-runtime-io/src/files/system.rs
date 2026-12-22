//! What the effect `FileSystem` does (PRG-53): what is in a folder without following links,
//! permissions, and temporary folders.

use std::fs::{self, DirBuilder, FileType, Permissions};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;
use std::{env, io};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::moving;
use super::paths::{call, name_of, with_path};
use super::problems::{self, FileProblem};
use crate::machine::random;
use crate::results;

/// The bits of the permissions that a program reads and changes.
pub(super) const PERMISSIONS: u32 = 0o777;

/// `FileSystem.entries(path)`: what is directly in a folder, in the order of `Ord` for `String`.
#[must_use]
pub fn entries(path: u64) -> Pair {
    let work = |path: &str| {
        let problem = |error: &io::Error| {
            if error.kind() == io::ErrorKind::NotADirectory {
                // `NotFound` would say that there is nothing.
                return FileProblem::Other("it is not a folder".to_owned());
            }
            problems::of(error, call("scandir", path))
        };
        let mut found = Vec::new();
        let folder = fs::read_dir(path).map_err(|error| problem(&error))?;
        for entry in folder {
            let entry = entry.map_err(|error| problem(&error))?;
            let kind = entry.file_type().map_err(|error| problem(&error))?;
            found.push((name_of(entry.file_name())?, kind_of(kind)));
        }
        found.sort();
        let before = if path.ends_with('/') { "" } else { "/" };
        let found = found.into_iter();
        let found = found.map(|(name, kind)| (format!("{path}{before}{name}"), kind));
        Ok(found.collect::<Vec<_>>())
    };
    with_path(&text::string(path), work, |found| {
        let entries = found.iter().map(|(path, kind)| {
            let kind = values::fields(*kind, &[], 0);
            values::fields(0, &[text::new(path), kind], 0b11)
        });
        results::ok_object(values::object_array(&entries.collect::<Vec<_>>()))
    })
}

/// The position of the variant of `Kind`.
fn kind_of(kind: FileType) -> u16 {
    if kind.is_file() {
        0
    } else if kind.is_dir() {
        1
    } else if kind.is_symlink() {
        2
    } else {
        3
    }
}

/// `FileSystem.permissions(path)`.
#[must_use]
pub fn permissions(path: u64) -> Pair {
    let work = |path: &str| {
        let found = fs::metadata(path).map_err(|error| problems::of(&error, call("stat", path)))?;
        Ok(found.permissions().mode() & PERMISSIONS)
    };
    with_path(&text::string(path), work, |mode| {
        results::ok_number(u64::from(mode))
    })
}

/// `FileSystem.set_permissions(path, permissions)`.
#[must_use]
pub fn set_permissions(path: u64, permissions: u64) -> Pair {
    let work = move |path: &str| {
        let wanted = u32::try_from(permissions).ok();
        let Some(mode) = wanted.filter(|mode| mode & !PERMISSIONS == 0) else {
            let message = format!("0o{permissions:o} is more than the permissions 0o777");
            return Err(FileProblem::Other(message));
        };
        fs::set_permissions(path, Permissions::from_mode(mode))
            .map_err(|error| problems::of(&error, call("chmod", path)))
    };
    with_path(&text::string(path), work, |()| results::ok_number(0))
}

/// `FileSystem.create_temporary_folder()`: nobody can guess its name, and nobody else can open it.
#[must_use]
pub fn create_temporary_folder() -> Pair {
    let mut bytes = [0; 16];
    random::fill(&mut bytes);
    let name = format!("asterion-{:032x}", u128::from_be_bytes(bytes));
    let path = env::temp_dir().join(name).to_string_lossy().into_owned();
    let work = |path: &str| {
        DirBuilder::new()
            .mode(0o700)
            .create(path)
            .map(|()| path.to_owned())
            .map_err(|error| problems::of(&error, call("mkdir", path)))
    };
    with_path(&path, work, |path| results::ok_object(text::new(&path)))
}

/// `FileSystem.remove_all(path)`: works with the names that the system has, also those that are not
/// UTF-8.
#[must_use]
pub fn remove_all(path: u64) -> Pair {
    let work = |path: &str| {
        let removed = moving::remove(Path::new(path));
        let removed = removed.map_err(|error| problems::of(&error, call("rm", path)));
        if removed == Err(FileProblem::NotFound) {
            return Ok(());
        }
        removed
    };
    with_path(&text::string(path), work, |()| results::ok_number(0))
}
