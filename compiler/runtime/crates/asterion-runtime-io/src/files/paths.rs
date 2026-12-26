//! What is done with paths: listing, creating, changing, and removing files and folders.

use std::fs::{self, DirBuilder, File, FileTimes, OpenOptions, Permissions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt, chown};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::facts::Kind;
use super::permissions::PERMISSIONS;
use super::problems::{self, Failed, FileProblem};
use super::{moving, names, places};
use crate::machine::random;
use crate::results;

/// A path as the program wrote it and as the system knows it, and what is tried with it.
pub(super) struct Place {
    pub(super) text: String,
    pub(super) path: PathBuf,
    tried: String,
}

impl Place {
    pub(super) fn of(tried: impl Into<String>, text: &str) -> Result<Place, Failed> {
        let tried = tried.into();
        let Some(path) = names::path(text) else {
            let problem = FileProblem::Other("no path can have a zero character".to_owned());
            return Err(Failed::new(tried, text, problem));
        };
        Ok(Place {
            text: text.to_owned(),
            path,
            tried,
        })
    }

    pub(super) fn problem(&self, problem: FileProblem) -> Failed {
        Failed::new(self.tried.clone(), &self.text, problem)
    }

    pub(super) fn failed(&self, error: &io::Error) -> Failed {
        Failed::of(self.tried.clone(), &self.text, error)
    }

    /// The failure to make something new at the path.
    pub(super) fn not_made(&self, error: &io::Error) -> Failed {
        Failed::to_make(self.tried.clone(), &self.text, error)
    }
}

/// Runs work with a path on a thread for work that blocks, and makes its answer.
pub(super) fn with_path<T: Send + 'static>(
    tried: &'static str,
    path: u64,
    work: impl FnOnce(&Place) -> Result<T, Failed> + Send + 'static,
    make: impl FnOnce(T) -> u64,
) -> Pair {
    let path = text::string(path);
    problems::wait(move || work(&Place::of(tried, &path)?), make)
}

/// The same for work that changes something, which a task that is cancelled does not leave.
fn change_path(
    tried: &'static str,
    path: u64,
    work: impl FnOnce(&Place) -> Result<(), Failed> + Send + 'static,
) -> Pair {
    let path = text::string(path);
    problems::change(
        move || work(&Place::of(tried, &path)?),
        |()| results::ok_number(0),
    )
}

/// Something that is directly in a folder.
pub(super) struct Entry {
    pub(super) path: String,
    pub(super) kind: Kind,
}

impl Entry {
    /// The value of `Entry`.
    pub(super) fn object(&self) -> u64 {
        values::fields(0, &[text::new(&self.path), self.kind.object()], 0b11)
    }
}

/// `Files.entries(path)`: what is directly in a folder, in the order of `Ord` for `String`.
#[must_use]
pub fn entries(path: u64) -> Pair {
    let work = |place: &Place| {
        let folder = fs::read_dir(&place.path).map_err(|error| not_listed(place, &error))?;
        let mut found = Vec::new();
        for entry in folder {
            let entry = entry.map_err(|error| place.failed(&error))?;
            let kind = entry.file_type().map_err(|error| place.failed(&error))?;
            found.push(Entry {
                path: names::within(&place.text, &names::text(&entry.file_name())),
                kind: Kind::of(kind),
            });
        }
        found.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(found)
    };
    with_path("list", path, work, |found| {
        let entries: Vec<u64> = found.iter().map(Entry::object).collect();
        results::ok_object(values::object_array(&entries))
    })
}

/// The failure to list what is at a path: `a/b` is not there if `a` is a file, and neither is what a link to
/// it leads to, and `a` is no folder.
pub(super) fn not_listed(place: &Place, error: &io::Error) -> Failed {
    if error.kind() == io::ErrorKind::NotADirectory && place.path.metadata().is_ok() {
        return place.problem(FileProblem::NotFolder);
    }
    place.failed(error)
}

/// `Files.create_folder(path)`, with the folders above it that are missing.
#[must_use]
pub fn create_folder(path: u64) -> Pair {
    let work =
        |place: &Place| fs::create_dir_all(&place.path).map_err(|error| place.not_made(&error));
    change_path("create the folder", path, work)
}

/// `Files.create_temporary_folder()`: nobody can guess its name, and nobody else can open it.
#[must_use]
pub fn create_temporary_folder() -> Pair {
    let mut bytes = [0; 16];
    random::fill(&mut bytes);
    let name = format!("asterion-{:032x}", u128::from_be_bytes(bytes));
    let work = move || {
        let path = names::within(&places::temporary(), &name);
        let place = Place::of("create the folder", &path)?;
        let made = DirBuilder::new().mode(0o700).create(&place.path);
        made.map_err(|error| place.not_made(&error))?;
        Ok(path)
    };
    problems::change(work, |path| results::ok_object(text::new(&path)))
}

/// `Files.remove(path)`: a file, or a folder that is empty.
#[must_use]
pub fn remove(path: u64) -> Pair {
    let work = |place: &Place| {
        let removed = itself(&place.path).and_then(|path| {
            if fs::symlink_metadata(&path)?.is_dir() {
                fs::remove_dir(&path)
            } else {
                fs::remove_file(&path)
            }
        });
        removed.map_err(|error| place.failed(&error))
    };
    change_path("remove", path, work)
}

/// `Files.remove_all(path)`. The standard library of Rust opens each folder from the one above it, so
/// a link that somebody puts in the place of a folder meanwhile leads nowhere.
#[must_use]
pub fn remove_all(path: u64) -> Pair {
    let work = |place: &Place| {
        // A path that a program puts together from a text that is empty by mistake ends up here.
        if is_root(&place.path) {
            let message = "that would remove everything".to_owned();
            return Err(place.problem(FileProblem::Other(message)));
        }
        match itself(&place.path).and_then(|path| moving::remove(&path)) {
            Err(error) if problems::of(&error) != FileProblem::NotFound => {
                Err(place.failed(&error))
            }
            Ok(()) | Err(_) => Ok(()),
        }
    };
    change_path("remove", path, work)
}

/// The path under which something can be removed. `link/` is the folder that a link leads to, so its files would go
/// and the link would stay, and nothing can be removed as `.` or `..`.
fn itself(path: &Path) -> io::Result<PathBuf> {
    // This fails for `file/`.
    fs::symlink_metadata(path)?;
    // This leaves a `/` and a `/.` at the end out.
    let short: PathBuf = path.components().collect();
    if short.file_name().is_some() {
        Ok(short)
    } else {
        fs::canonicalize(path)
    }
}

/// Whether a path is the root, and not a link to it.
fn is_root(path: &Path) -> bool {
    let is_folder = fs::symlink_metadata(path).is_ok_and(|found| found.is_dir());
    is_folder && fs::canonicalize(path).is_ok_and(|real| real.parent().is_none())
}

/// `Files.set_permissions(path, permissions)`.
#[must_use]
pub fn set_permissions(path: u64, permissions: u64) -> Pair {
    let work = move |place: &Place| {
        let wanted = u32::try_from(permissions).ok();
        let Some(mode) = wanted.filter(|mode| mode & !PERMISSIONS == 0) else {
            let message = format!("0o{permissions:o} is more than 0o777");
            return Err(place.problem(FileProblem::Other(message)));
        };
        fs::set_permissions(&place.path, Permissions::from_mode(mode))
            .map_err(|error| place.failed(&error))
    };
    change_path("change the permissions of", path, work)
}

/// `Files.set_owner(path, user, group)`.
#[must_use]
pub fn set_owner(path: u64, user: u64, group: u64) -> Pair {
    let work = move |place: &Place| {
        let id = |number: Option<u64>| number.and_then(|number| u32::try_from(number).ok());
        chown(&place.path, id(Some(user)), id(Some(group))).map_err(|error| place.failed(&error))
    };
    change_path("change the owner of", path, work)
}

/// `Files.change_dates(path, changed, read)`, where `None` keeps a date.
#[must_use]
pub fn change_dates(path: u64, changed: u64, read: u64) -> Pair {
    let (changed, read) = (moment(changed), moment(read));
    let work = move |place: &Place| {
        let mut times = FileTimes::new();
        if let Some(changed) = changed {
            times = times.set_modified(changed);
        }
        if let Some(read) = read {
            times = times.set_accessed(read);
        }
        let options = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(&place.path);
        let set = options.or_else(|_| File::options().write(true).open(&place.path));
        set.and_then(|file| file.set_times(times))
            .map_err(|error| place.failed(&error))
    };
    change_path("change the dates of", path, work)
}

/// The moment in an `Option[Time]`.
fn moment(option: u64) -> Option<SystemTime> {
    if values::tag(option) != 0 {
        return None;
    }
    let micros = objects::field(option, 0).cast_signed();
    let length = Duration::from_micros(micros.unsigned_abs());
    if micros < 0 {
        UNIX_EPOCH.checked_sub(length)
    } else {
        UNIX_EPOCH.checked_add(length)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::is_root;

    // [PRG-53]
    #[test]
    fn the_root_is_known_under_every_name() {
        assert!(
            is_root(Path::new("/")) && is_root(Path::new("//")) && is_root(Path::new("/tmp/.."))
        );
        assert!(!is_root(Path::new("/tmp")) && !is_root(Path::new("/none/..")));
        // The system has a link to the root of each process.
        assert!(!is_root(Path::new("/proc/self/root")));
    }
}
