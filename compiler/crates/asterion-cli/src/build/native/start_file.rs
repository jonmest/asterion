//! The file of a start program.

use std::io::{self, Write};
use std::path::PathBuf;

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

/// The start program of the runtime library for a machine.
pub(super) fn read(start: Start, machine: Machine) -> Result<Vec<u8>, Unusable> {
    let path = path(start, machine).map_err(Unusable::Nowhere)?;
    match disk::read(&path) {
        Ok(bytes) if Machine::of_executable(&bytes) != Some(machine) => {
            Err(Unusable::OtherMachine { path, machine })
        }
        Ok(bytes) if !StartMark::is_in(&bytes) => Err(Unusable::OtherVersion {
            path,
            start,
            machine,
        }),
        Ok(bytes) => Ok(bytes),
        Err(error) => Err(Unusable::Unreadable {
            path,
            error,
            start,
            machine,
        }),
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
