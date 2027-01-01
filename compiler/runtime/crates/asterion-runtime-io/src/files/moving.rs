//! `Files.move` (PRG-13): one step on the same disk, and a copy that then takes the place of the old
//! file or folder on another one.

use std::fs::{self, DirBuilder, File, FileTimes, Metadata, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, symlink};
use std::path::Path;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::text;

use super::paths::Place;
use super::problems::{self, Failed, FileProblem};
use super::{copying, names, permissions, replacing};
use crate::results;

/// `Files.move(from, to)`.
#[must_use]
pub fn move_to(from: u64, to: u64) -> Pair {
    let (from, to) = (text::string(from), text::string(to));
    let work = move || {
        let tried = format!("move `{from}` to");
        let way = Way {
            from: Place::of_owned("move", from)?,
            to: Place::of_owned(tried, to)?,
        };
        moved(&way)
    };
    problems::change(work, |()| results::ok_number(0))
}

/// From where something moves, and to where.
struct Way {
    from: Place,
    to: Place,
}

fn moved(way: &Way) -> Result<(), Failed> {
    let (from, to) = (&way.from.path, &way.to.path);
    match save_file(from).and_then(|()| fs::rename(from, to)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => across(way),
        Err(error) => Err(refused(&error, way)),
    }
}

/// Waits until the content of the file at `path` is on the disk, so that a crash of the machine
/// leaves no empty file at its new path. A folder, and a file that cannot be read, are left as they
/// are.
fn save_file(path: &Path) -> io::Result<()> {
    let is_file = fs::symlink_metadata(path).is_ok_and(|found| found.is_file());
    match is_file.then(|| File::open(path)) {
        Some(Ok(file)) => replacing::save_content(&file),
        Some(Err(_)) | None => Ok(()),
    }
}

/// The failure of a step, with the path that is the reason.
fn refused(error: &io::Error, way: &Way) -> Failed {
    let (from, to) = (&way.from, &way.to);
    let old = match fs::symlink_metadata(&from.path) {
        Ok(old) => old,
        Err(error) => return from.failed(&error),
    };
    let is_there = |place: &Place| fs::symlink_metadata(&place.path).is_ok();
    match error.raw_os_error() {
        Some(libc::EISDIR) => to.problem(FileProblem::IsFolder),
        // The system says so of a file in the folder whose place it should take, and of a folder that is written as
        // `folder/` or `folder/.`.
        Some(libc::ENOTEMPTY | libc::ENOTDIR | libc::EBUSY)
            if !old.is_dir() && to.path.is_dir() =>
        {
            to.problem(FileProblem::IsFolder)
        }
        // A folder that is not empty, or a file where `from` is a folder.
        Some(libc::ENOTEMPTY | libc::EEXIST) => to.problem(FileProblem::Exists),
        Some(libc::ENOTDIR) if is_there(to) => to.problem(FileProblem::Exists),
        Some(libc::ENOENT | libc::ENOTDIR | libc::ELOOP | libc::ENAMETOOLONG) => to.not_made(error),
        Some(libc::EINVAL) => {
            let message = "it would be inside of itself".to_owned();
            to.problem(FileProblem::Other(message))
        }
        Some(_) | None => from.failed(error),
    }
}

/// Whether what is at `from` can take the place of what is at `to`, so that nothing large is copied
/// first.
fn fits(from: &Path, to: &Path) -> io::Result<()> {
    let is_folder = fs::symlink_metadata(from)?.is_dir();
    let Ok(old) = fs::symlink_metadata(to) else {
        return Ok(());
    };
    let refused = match (is_folder, old.is_dir()) {
        (false, true) => libc::EISDIR,
        (true, false) => libc::ENOTDIR,
        (true, true) if fs::read_dir(to)?.next().is_some() => libc::ENOTEMPTY,
        (true, true) | (false, false) => return Ok(()),
    };
    Err(io::Error::from_raw_os_error(refused))
}

/// Moves something to another disk. The old one goes only when the whole copy is in its place.
fn across(way: &Way) -> Result<(), Failed> {
    let (from, to) = (&way.from.path, &way.to.path);
    fits(from, to).map_err(|error| refused(&error, way))?;
    let new = replacing::beside(to);
    let whole = copy(from, &new, way)
        .and_then(|()| fs::rename(&new, to).map_err(|error| refused(&error, way)));
    if let Err(failed) = whole {
        remove(&new).ok();
        return Err(failed);
    }
    remove(from).map_err(|error| failed(&error, from))
}

/// Removes a file, a link, or a folder with everything in it.
pub(super) fn remove(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn failed(error: &io::Error, path: &Path) -> Failed {
    Failed::of("move", &names::text(path.as_os_str()), error)
}

/// Copies what is at `from` to `new`, where nothing is, with permissions and dates. A failure to
/// write names the path where the copy goes at the end.
fn copy(from: &Path, new: &Path, way: &Way) -> Result<(), Failed> {
    let reading = |error: io::Error| failed(&error, from);
    let writing = |error: io::Error| way.to.failed(&error);
    problems::go_on().map_err(reading)?;
    let old = fs::symlink_metadata(from).map_err(reading)?;
    if old.is_symlink() {
        let target = fs::read_link(from).map_err(reading)?;
        return symlink(target, new).map_err(writing);
    }
    if old.is_dir() {
        DirBuilder::new().mode(0o700).create(new).map_err(writing)?;
        for entry in fs::read_dir(from).map_err(reading)? {
            let name = entry.map_err(reading)?.file_name();
            copy(&from.join(&name), &new.join(&name), way)?;
        }
        let folder = File::open(new).map_err(writing)?;
        return finish(&folder, &old).map_err(writing);
    }
    if !old.is_file() {
        let message = "only files, folders, and links can be moved to another disk";
        let problem = FileProblem::Other(message.to_owned());
        return Err(Failed::new("move", &names::text(from.as_os_str()), problem));
    }
    let mut source = File::open(from).map_err(reading)?;
    let mut options = OpenOptions::new();
    let options = options.write(true).create_new(true);
    let options = options.mode(permissions::PRIVATE);
    let mut file = options.open(new).map_err(writing)?;
    copying::copy_parts(&mut source, &mut file).map_err(writing)?;
    finish(&file, &old).map_err(writing)
}

/// Gives a copy what the old one had, and waits until it is on the disk.
fn finish(copy: &File, old: &Metadata) -> io::Result<()> {
    replacing::take_over(copy, old)?;
    let times = FileTimes::new()
        .set_accessed(old.accessed()?)
        .set_modified(old.modified()?);
    copy.set_times(times)?;
    replacing::save_content(copy)
}

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
    use std::path::{Path, PathBuf};
    use std::{env, process};

    use super::{Place, Way, across};

    fn way(from: &Path, to: &Path) -> Way {
        let place = |path: &Path| Place::of("move", path.to_str().unwrap()).unwrap();
        Way {
            from: place(from),
            to: place(to),
        }
    }

    /// An empty folder of this test.
    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("asterion-{name}-{}", process::id()));
        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    // [PRG-13]
    #[test]
    fn what_moves_to_another_disk_keeps_its_permissions_dates_and_links() {
        let folder = folder("moving");
        let old = folder.join("old");
        fs::create_dir_all(old.join("inside")).unwrap();
        fs::write(old.join("inside/run.sh"), "echo").unwrap();
        fs::set_permissions(old.join("inside/run.sh"), Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(old.join("inside"), Permissions::from_mode(0o750)).unwrap();
        symlink("inside/run.sh", old.join("link")).unwrap();
        let before = fs::metadata(old.join("inside/run.sh")).unwrap();
        let new = folder.join("new");
        assert!(across(&way(&old, &new)).is_ok());
        let after = fs::metadata(new.join("inside/run.sh")).unwrap();
        assert_eq!(after.mode() & 0o777, 0o755);
        assert_eq!(after.modified().unwrap(), before.modified().unwrap());
        assert_eq!(
            fs::metadata(new.join("inside")).unwrap().mode() & 0o777,
            0o750
        );
        let target = fs::read_link(new.join("link")).unwrap();
        assert_eq!(target, PathBuf::from("inside/run.sh"));
        assert!(!old.exists());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    // [PRG-13]
    #[test]
    fn a_move_that_fails_leaves_the_old_one_whole_and_nothing_new() {
        let folder = folder("moving-fails");
        fs::write(folder.join("a"), "a").unwrap();
        fs::create_dir_all(folder.join("there/inside")).unwrap();
        let (from, to) = (folder.join("a"), folder.join("there"));
        let failed = across(&way(&from, &to)).unwrap_err();
        assert_eq!(failed.path, to.to_str().unwrap());
        assert_eq!(fs::read_to_string(&from).unwrap(), "a");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
        fs::remove_dir_all(folder).unwrap();
    }
}
