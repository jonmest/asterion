//! What is done with paths: listing, creating, changing, and removing files and folders.

use std::borrow::Cow;
use std::ffi::CString;
use std::fs::{self, DirBuilder, Metadata, Permissions};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt, chown};
use std::path::{Path, PathBuf};

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::facts::Kind;
use super::permissions::PERMISSIONS;
use super::problems::{self, Failed, FileProblem};
use super::{names, places};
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
        Place::of_owned(tried, text.to_owned())
    }

    /// The same for the text of a path that is already in a `String` of its own.
    pub(super) fn of_owned(tried: impl Into<String>, text: String) -> Result<Place, Failed> {
        let tried = tried.into();
        let Some(path) = names::path(&text) else {
            let problem = FileProblem::Other("no path can have a zero character".to_owned());
            return Err(Failed::new(tried, &text, problem));
        };
        Ok(Place { text, path, tried })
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
    problems::wait(move || work(&Place::of_owned(tried, path)?), make)
}

/// The same for work that changes something, which a task that is cancelled does not leave.
fn change_path(
    tried: &'static str,
    path: u64,
    work: impl FnOnce(&Place) -> Result<(), Failed> + Send + 'static,
) -> Pair {
    let path = text::string(path);
    problems::change(
        move || work(&Place::of_owned(tried, path)?),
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
                path: names::within_os(&place.text, &entry.file_name()),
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
    random::fill_small(&mut bytes);
    let name = format!("asterion-{:032x}", u128::from_be_bytes(bytes));
    let work = move || {
        let path = names::within(&places::temporary(), &name);
        let place = Place::of_owned("create the folder", path)?;
        let made = DirBuilder::new().mode(0o700).create(&place.path);
        made.map_err(|error| place.not_made(&error))?;
        Ok(place.text)
    };
    problems::change(work, |path| results::ok_object(text::new(&path)))
}

/// `Files.remove(path)`: a file, or a folder that is empty.
#[must_use]
pub fn remove(path: u64) -> Pair {
    let work = |place: &Place| {
        let removed = itself(&place.path).and_then(|(path, found)| {
            if found.is_dir() {
                fs::remove_dir(&*path)
            } else {
                fs::remove_file(&*path)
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
    change_path("remove", path, remove_all_at)
}

fn remove_all_at(place: &Place) -> Result<(), Failed> {
    let found = match fs::symlink_metadata(&place.path) {
        Ok(found) => found,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(place.failed(&error)),
    };
    // A path that a program puts together from a text that is empty by mistake ends up here.
    if is_root_found(&place.path, &found) {
        let message = "that would remove everything".to_owned();
        return Err(place.problem(FileProblem::Other(message)));
    }
    match itself_found(&place.path, found).and_then(|(path, found)| {
        if found.is_dir() {
            fs::remove_dir_all(&*path)
        } else {
            fs::remove_file(&*path)
        }
    }) {
        Err(error) if problems::of(&error) != FileProblem::NotFound => Err(place.failed(&error)),
        Ok(()) | Err(_) => Ok(()),
    }
}

/// The path under which something can be removed, and what is at it. `link/` is the folder that a link leads to, so
/// its files would go and the link would stay, and nothing can be removed as `.` or `..`.
fn itself(path: &Path) -> io::Result<(Cow<'_, Path>, Metadata)> {
    // This fails for `file/`.
    let found = fs::symlink_metadata(path)?;
    itself_found(path, found)
}

/// The same with what the first look at `path` found.
fn itself_found(path: &Path, found: Metadata) -> io::Result<(Cow<'_, Path>, Metadata)> {
    if is_short(path) {
        return Ok((Cow::Borrowed(path), found));
    }
    // This leaves a `/` and a `/.` at the end out.
    let short: PathBuf = path.components().collect();
    if short.file_name().is_some() {
        let found = fs::symlink_metadata(&short)?;
        Ok((Cow::Owned(short), found))
    } else {
        let real = fs::canonicalize(path)?;
        let found = fs::symlink_metadata(&real)?;
        Ok((Cow::Owned(real), found))
    }
}

/// Whether the path is already as `components` writes it, and has a name.
fn is_short(path: &Path) -> bool {
    let bytes = path.as_os_str().as_bytes();
    if bytes.is_empty() || bytes.ends_with(b"/") {
        return false;
    }
    let mut parts = bytes.split(|byte| *byte == b'/');
    if bytes.starts_with(b"/") {
        parts.next();
    }
    !parts.any(|part| part.is_empty() || part == b"." || part == b"..")
}

/// Whether a path is the root, and not a link to it.
#[cfg(test)]
fn is_root(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| is_root_found(path, &found))
}

/// The same with what the look at `path` found.
fn is_root_found(path: &Path, found: &Metadata) -> bool {
    found.is_dir() && fs::canonicalize(path).is_ok_and(|real| real.parent().is_none())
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
        // For the system, the largest number says that nothing changes.
        let id = |number: u64| u32::try_from(number).ok().filter(|id| *id != u32::MAX);
        let (Some(user), Some(group)) = (id(user), id(group)) else {
            let message = format!("no user and no group has the number {}", u32::MAX);
            return Err(place.problem(FileProblem::Other(message)));
        };
        chown(&place.path, Some(user), Some(group)).map_err(|error| place.failed(&error))
    };
    change_path("change the owner of", path, work)
}

/// `Files.change_dates(path, changed, read)`, where `None` keeps a date.
#[must_use]
pub fn change_dates(path: u64, changed: u64, read: u64) -> Pair {
    let times = [moment(read), moment(changed)];
    let work =
        move |place: &Place| set_times(&place.path, &times).map_err(|error| place.failed(&error));
    change_path("change the dates of", path, work)
}

/// Sets when something was read and changed. This needs no right to read or write it, only to be its user, so it is
/// not opened.
fn set_times(path: &Path, times: &[libc::timespec; 2]) -> io::Result<()> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: `path` ends with a zero, and `times` has the two that the call reads.
    let result = unsafe { libc::utimensat(libc::AT_FDCWD, path.as_ptr(), times.as_ptr(), 0) };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The moment in an `Option[Time]`, or what keeps the date that is there.
fn moment(option: u64) -> libc::timespec {
    if values::tag(option) != 0 {
        return libc::timespec {
            tv_sec: 0,
            tv_nsec: libc::UTIME_OMIT,
        };
    }
    let micros = objects::field(option, 0).cast_signed();
    libc::timespec {
        tv_sec: micros.div_euclid(1_000_000),
        tv_nsec: micros.rem_euclid(1_000_000) * 1000,
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;
    use std::path::Path;

    use super::{Place, is_root, itself, remove_all_at};

    // [PRG-53]
    #[test]
    fn a_short_path_is_not_copied_and_others_are_shortened() {
        let folder = std::env::temp_dir().join(format!("asterion-itself-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("file");
        std::fs::write(&path, b"x").unwrap();
        let (short, found) = itself(&path).unwrap();
        assert_eq!(short.as_ref(), path.as_path());
        assert!(found.is_file());
        let file_slash = format!("{}/", path.display());
        assert!(itself(Path::new(&file_slash)).is_err());
        let trailing = format!("{}/", folder.display());
        let (short, _) = itself(Path::new(&trailing)).unwrap();
        assert_eq!(short.as_ref(), folder.as_path());
        let dotted = format!("{}/./", folder.display());
        let (short, _) = itself(Path::new(&dotted)).unwrap();
        assert_eq!(short.as_ref(), folder.as_path());
        std::fs::remove_dir_all(folder).unwrap();
    }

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

    // [PRG-53]
    #[test]
    fn remove_all_removes_a_folder_and_takes_a_trailing_slash_from_a_link() {
        let folder = std::env::temp_dir().join(format!("asterion-remove-{}", std::process::id()));
        let tree = folder.join("tree");
        std::fs::create_dir_all(tree.join("inside")).unwrap();
        std::fs::write(tree.join("inside/file"), b"x").unwrap();
        let tree_place = Place::of_owned("remove", tree.to_str().unwrap().to_owned()).unwrap();
        assert!(remove_all_at(&tree_place).is_ok());
        assert!(!tree.exists());
        let target = folder.join("target");
        std::fs::create_dir_all(&target).unwrap();
        let link = folder.join("link");
        symlink(&target, &link).unwrap();
        let slash = format!("{}/", link.display());
        let link_place = Place::of_owned("remove", slash).unwrap();
        assert!(remove_all_at(&link_place).is_ok());
        assert!(!link.exists());
        assert!(target.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
