//! The file of a start program.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use asterion_codegen_native::{Machine, StartMark};

use crate::build::native::starts::{self, Start};
use crate::disk;

/// Why a start program cannot be used.
pub(super) enum Unusable {
    /// Its file cannot be found.
    Nowhere(io::Error),
    /// It is for another machine.
    OtherMachine { path: PathBuf, machine: Machine },
    /// It is of another version of the compiler.
    OtherVersion {
        path: PathBuf,
        start: Start,
        machine: Machine,
    },
    /// Its file cannot be read.
    Unreadable {
        path: PathBuf,
        error: io::Error,
        start: Start,
        machine: Machine,
    },
}

/// Where the start program for a machine is: the file that `ASTERION_RUNTIME` names, or the one
/// next to `asterion` that the program needs.
pub(super) fn path(start: Start, machine: Machine) -> io::Result<PathBuf> {
    match disk::variable("ASTERION_RUNTIME") {
        Some(path) => Ok(PathBuf::from(path)),
        None => disk::next_to_self(&start.file(machine)),
    }
}

/// A start program that was read and checked, with the stamp of its file.
struct Cached {
    path: PathBuf,
    stamp: disk::Stamp,
    bytes: Arc<[u8]>,
}

/// The start programs that were read and checked, so that builds and rebuilds need not read and scan
/// them again while their files do not change.
static CACHE: Mutex<Vec<Cached>> = Mutex::new(Vec::new());

/// The start program of the runtime library for a machine.
pub(super) fn read(start: Start, machine: Machine) -> Result<Arc<[u8]>, Unusable> {
    let path = path(start, machine).map_err(Unusable::Nowhere)?;
    read_from(path, start, machine)
}

/// Reads and checks the start program at `path`, using the kept copy if its stamp is the same.
fn read_from(path: PathBuf, start: Start, machine: Machine) -> Result<Arc<[u8]>, Unusable> {
    let stamp = disk::stamp(&path).ok();
    if let Some(bytes) = stamp.and_then(|stamp| kept(&path, stamp)) {
        return Ok(bytes);
    }
    match disk::read(&path) {
        Ok(bytes) if Machine::of_executable(&bytes) != Some(machine) => {
            Err(Unusable::OtherMachine { path, machine })
        }
        Ok(bytes) if !StartMark::is_in(&bytes) => Err(Unusable::OtherVersion {
            path,
            start,
            machine,
        }),
        Ok(bytes) => {
            let bytes: Arc<[u8]> = Arc::from(bytes);
            if let Some(stamp) = stamp.or_else(|| disk::stamp(&path).ok()) {
                remember(path, stamp, Arc::clone(&bytes));
            }
            Ok(bytes)
        }
        Err(error) => Err(Unusable::Unreadable {
            path,
            error,
            start,
            machine,
        }),
    }
}

/// The kept bytes at `path` with this stamp, if they were read before.
fn kept(path: &Path, stamp: disk::Stamp) -> Option<Arc<[u8]>> {
    let cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    cache
        .iter()
        .find(|entry| entry.path == path && entry.stamp == stamp)
        .map(|entry| Arc::clone(&entry.bytes))
}

/// Keeps the checked bytes of `path` for the given stamp.
fn remember(path: PathBuf, stamp: disk::Stamp, bytes: Arc<[u8]>) {
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(entry) = cache.iter_mut().find(|entry| entry.path == path) {
        entry.stamp = stamp;
        entry.bytes = bytes;
    } else {
        cache.push(Cached { path, stamp, bytes });
    }
}

/// What was read, or `None` after the problem was shown.
pub(super) fn shown<Read>(
    read: Result<Read, Unusable>,
    err: &mut impl Write,
) -> io::Result<Option<Read>> {
    match read {
        Ok(read) => return Ok(Some(read)),
        Err(Unusable::Nowhere(error)) => return Err(error),
        Err(Unusable::OtherMachine { path, machine }) => writeln!(
            err,
            "error: the runtime library at {} is not for {}",
            path.display(),
            machine.name()
        )?,
        Err(Unusable::OtherVersion {
            path,
            start,
            machine,
        }) => writeln!(
            err,
            "error: the runtime library at {} was built for another version of `asterion`\n  {}",
            path.display(),
            starts::source(&starts::recipe(start, machine))
        )?,
        Err(Unusable::Unreadable {
            path,
            error,
            start,
            machine,
        }) => {
            let reason = format!("{}: {error}", path.display());
            writeln!(err, "error: {}", starts::missing(start, machine, &reason))?;
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Arc;

    use asterion_codegen_native::{Machine, StartMark};

    use super::{Unusable, read_from};
    use crate::build::native::starts::Start;

    /// A folder that only this test uses.
    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("asterion-start-file-{name}-{}", std::process::id()));
        fs::remove_dir_all(&folder).ok();
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A start program for `machine`, with bytes that differ by `tail`.
    fn start(machine: Machine, tail: u8) -> Vec<u8> {
        let number = if machine == Machine::X64 { 0x3e } else { 0xb7 };
        let mut bytes = b"\x7fELF\x02\x01".to_vec();
        bytes.resize(18, 0);
        bytes.extend([number, 0]);
        bytes.resize(4096, 0);
        bytes.extend(StartMark::HERE.bytes());
        bytes.extend(std::iter::repeat_n(tail, usize::from(tail) + 16));
        bytes
    }

    // [ARC-18]
    #[test]
    fn a_checked_start_program_is_kept_until_its_file_changes() {
        let path = folder("kept").join("start");
        let first = start(Machine::X64, 1);
        fs::write(&path, &first).unwrap();
        let read = read_from(path.clone(), Start::Plain, Machine::X64)
            .ok()
            .unwrap();
        let again = read_from(path.clone(), Start::Plain, Machine::X64)
            .ok()
            .unwrap();
        assert!(Arc::ptr_eq(&read, &again));
        let second = start(Machine::X64, 2);
        assert_ne!(first.len(), second.len());
        fs::write(&path, &second).unwrap();
        let changed = read_from(path.clone(), Start::Plain, Machine::X64)
            .ok()
            .unwrap();
        assert!(!Arc::ptr_eq(&read, &changed));
        assert_eq!(changed.as_ref(), second.as_slice());
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }

    // [ARC-18]
    #[test]
    fn a_start_program_for_another_machine_is_not_kept() {
        let path = folder("wrong").join("start");
        fs::write(&path, start(Machine::Arm64, 1)).unwrap();
        let problem = read_from(path.clone(), Start::Plain, Machine::X64);
        assert!(matches!(problem, Err(Unusable::OtherMachine { .. })));
        fs::remove_dir_all(path.parent().unwrap()).ok();
    }
}
