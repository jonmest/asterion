//! The folders that a system has for every user, and the room on a disk.

use std::env;
use std::ffi::{CString, OsString};
use std::io;
use std::mem;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::names;
use super::paths::{self, Place};
use super::problems::{self, Failed, FileProblem};
use crate::results;

/// `Files.folder(which)`.
#[must_use]
pub fn folder(which: u64) -> Pair {
    let which = values::tag(which);
    let work = move || match which {
        0 => {
            let current = env::current_dir();
            let current = current.map_err(|error| Failed::of("find the folder", ".", &error))?;
            Ok(names::text(current.as_os_str()))
        }
        1 => home(),
        2 => below_home("XDG_CONFIG_HOME", ".config"),
        3 => below_home("XDG_DATA_HOME", ".local/share"),
        4 => below_home("XDG_CACHE_HOME", ".cache"),
        _ => Ok(temporary()),
    };
    problems::wait(work, |path| results::ok_object(text::new(&path)))
}

/// The value of an environment variable, if it is a path that starts at the root. Others do not
/// count, as the rules for the folders of desktops say.
fn variable(name: &str) -> Option<OsString> {
    env::var_os(name).filter(|value| Path::new(value).is_absolute())
}

fn home() -> Result<String, Failed> {
    let found = variable("HOME").map(PathBuf::from).or_else(env::home_dir);
    let known = found.filter(|path| path.is_absolute());
    known
        .map(|path| names::text(path.as_os_str()))
        .ok_or_else(|| {
            let problem = FileProblem::Other("this user has none".to_owned());
            Failed::new("find the home folder", "~", problem)
        })
}

/// The folder that a variable names, or else one below the home folder.
fn below_home(name: &str, usual: &str) -> Result<String, Failed> {
    match variable(name) {
        Some(path) => Ok(names::text(&path)),
        None => Ok(names::within(&home()?, usual)),
    }
}

/// The folder of the system for temporary files.
pub(super) fn temporary() -> String {
    names::text(env::temp_dir().as_os_str())
}

/// The room on a disk, in bytes.
struct Space {
    total: u64,
    free: u64,
}

/// `Files.space(path)`.
#[must_use]
pub fn space(path: u64) -> Pair {
    let work = |place: &Place| space_at(&place.path).map_err(|error| place.failed(&error));
    paths::with_path("look at the disk of", path, work, |space| {
        results::ok_object(values::fields(0, &[space.total, space.free], 0))
    })
}

fn space_at(path: &Path) -> io::Result<Space> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: an all-zero `statvfs` is a valid value, which the call below fills in.
    let mut found: libc::statvfs = unsafe { mem::zeroed() };
    // SAFETY: `path` ends with a zero, and `found` is valid for writing.
    if unsafe { libc::statvfs(path.as_ptr(), &raw mut found) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // What only the administrator may fill is not free for a program.
    Ok(Space {
        total: found.f_blocks.saturating_mul(found.f_frsize),
        free: found.f_bavail.saturating_mul(found.f_frsize),
    })
}
