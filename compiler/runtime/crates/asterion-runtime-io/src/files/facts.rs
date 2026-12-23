//! What is known about files and folders: `Files.info`, `Files.link_info`, and their value.

use std::fs::{self, FileType, Metadata};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::time::UNIX_EPOCH;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::paths;
use super::permissions::PERMISSIONS;
use crate::results;

/// The variants of `Kind`, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    PlainFile,
    Folder,
    Link,
    Pipe,
    Socket,
    Device,
}

impl Kind {
    pub(super) fn of(found: FileType) -> Kind {
        if found.is_file() {
            Kind::PlainFile
        } else if found.is_dir() {
            Kind::Folder
        } else if found.is_symlink() {
            Kind::Link
        } else if found.is_fifo() {
            Kind::Pipe
        } else if found.is_socket() {
            Kind::Socket
        } else {
            Kind::Device
        }
    }

    /// The value of `Kind`.
    pub(super) fn object(self) -> u64 {
        let tag = match self {
            Kind::PlainFile => 0,
            Kind::Folder => 1,
            Kind::Link => 2,
            Kind::Pipe => 3,
            Kind::Socket => 4,
            Kind::Device => 5,
        };
        values::fields(tag, &[], 0)
    }
}

/// What is known about a file or folder.
pub(super) struct Facts {
    kind: Kind,
    size: u64,
    changed: i64,
    read: i64,
    created: Option<i64>,
    permissions: u32,
    user: u32,
    group: u32,
    links: u64,
    disk: u64,
    number: u64,
}

impl Facts {
    pub(super) fn of(found: &Metadata) -> Facts {
        let kind = Kind::of(found.file_type());
        let created = found.created().ok().and_then(|time| {
            let since = time.duration_since(UNIX_EPOCH).ok()?;
            i64::try_from(since.as_micros()).ok()
        });
        Facts {
            kind,
            // That of a folder is the size of its list, which says nothing about what is in it.
            size: if kind == Kind::PlainFile {
                found.len()
            } else {
                0
            },
            changed: micros(found.mtime(), found.mtime_nsec()),
            read: micros(found.atime(), found.atime_nsec()),
            created,
            permissions: found.mode() & PERMISSIONS,
            user: found.uid(),
            group: found.gid(),
            // The number of a folder is about the folders in it, on some disks.
            links: if kind == Kind::Folder {
                1
            } else {
                found.nlink()
            },
            disk: found.dev(),
            number: found.ino(),
        }
    }
}

/// A moment in microseconds. Before 1970, the seconds are negative and the rest is not.
fn micros(seconds: i64, nanos: i64) -> i64 {
    seconds
        .saturating_mul(1_000_000)
        .saturating_add(nanos / 1000)
}

/// The value `Ok` with an `Info`.
pub(super) fn object(facts: &Facts) -> u64 {
    let created = match facts.created {
        Some(time) => values::fields(0, &[time.cast_unsigned()], 0),
        None => text::none(),
    };
    let id = text::new(&format!("{}:{}", facts.disk, facts.number));
    let fields = [
        facts.kind.object(),
        facts.size,
        facts.changed.cast_unsigned(),
        facts.read.cast_unsigned(),
        created,
        u64::from(facts.permissions),
        u64::from(facts.user),
        u64::from(facts.group),
        facts.links,
        id,
    ];
    results::ok_object(values::fields(0, &fields, 0b10_0001_0001))
}

/// `Files.info(path)`: of what a link leads to.
#[must_use]
pub fn info(path: u64) -> Pair {
    let work = |place: &paths::Place| {
        let found = fs::metadata(&place.path).map_err(|error| place.failed(&error))?;
        Ok(Facts::of(&found))
    };
    paths::with_path("look at", path, work, |facts| object(&facts))
}

/// `Files.link_info(path)`: of a link itself.
#[must_use]
pub fn link_info(path: u64) -> Pair {
    let work = |place: &paths::Place| {
        let found = fs::symlink_metadata(&place.path).map_err(|error| place.failed(&error))?;
        Ok(Facts::of(&found))
    };
    paths::with_path("look at", path, work, |facts| object(&facts))
}

#[cfg(test)]
mod tests {
    use super::micros;

    // [PRG-13]
    #[test]
    fn moments_before_1970_are_before_1970() {
        assert_eq!(micros(-1, 999_999_000), -1);
        assert_eq!(micros(2, 5_999_999), 2_005_999);
    }
}
