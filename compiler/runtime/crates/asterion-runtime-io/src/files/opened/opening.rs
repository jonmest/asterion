//! `Files.open_file` and `Files.replace_file`.

use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::path::Path;
use std::sync::{Arc, Mutex};

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::{text, values};

use super::file::{AtOnce, Mode, OpenFile, Waiting};
use crate::files::paths::Place;
use crate::files::permissions::{self, Access, NEW_FILE, PRIVATE};
use crate::files::problems::{self, Failed, FileProblem};
use crate::files::replacing;
use crate::handles::{self, Opened};
use crate::results;

/// The position of the variant `Private` of `Mode`.
const PRIVATE_MODE: u16 = 5;

/// Why a named pipe is not opened.
const PIPE: &str = "it is a named pipe, which waits for another program";

/// `Files.open_file(path, mode)`.
#[must_use]
pub fn open(path: u64, mode: u64) -> Pair {
    let (mode, access) = mode_of(mode);
    opened(text::string(path), mode, access)
}

/// `Files.replace_file(path, private)`.
#[must_use]
pub fn replace(path: u64, private: u64) -> Pair {
    let access = if private == 0 {
        Access::Usual
    } else {
        Access::Private
    };
    opened(text::string(path), Mode::Replace, access)
}

fn opened(path: String, mode: Mode, access: Access) -> Pair {
    let changes = mode.can_write() || mode == Mode::Replace;
    let work = move || open_file(path, mode, access);
    let make = |file| {
        let Opened { number, held } = handles::opened(Arc::new(Mutex::new(file)));
        results::ok_object(values::fields(0, &[number, held], 0b10))
    };
    // Opening can make a file, or empty one.
    if changes {
        problems::change(work, make)
    } else {
        problems::wait(work, make)
    }
}

/// The mode in a value of `Mode`, and whether `Private` is around it.
fn mode_of(mut value: u64) -> (Mode, Access) {
    let mut access = Access::Usual;
    let tag = loop {
        match Shape::from_word(memory::read(value, SHAPE)).map(|shape| shape.tag) {
            Some(PRIVATE_MODE) => {
                access = Access::Private;
                value = objects::field(value, 0);
            }
            tag => break tag,
        }
    };
    let mode = match tag {
        Some(1) => Mode::Write,
        Some(2) => Mode::Append,
        Some(3) => Mode::CreateNew,
        Some(4) => Mode::ReadWrite,
        Some(_) | None => Mode::Read,
    };
    (mode, access)
}

/// Opens a file. A folder is `IsFolder`, and what waits for another program is no file.
pub(super) fn open_file(path: String, mode: Mode, access: Access) -> Result<OpenFile, Failed> {
    let place = Place::of_owned("open", path)?;
    let opened = match mode {
        Mode::Replace => replacing::open(&place.path, access),
        Mode::Read | Mode::Write | Mode::Append | Mode::CreateNew | Mode::ReadWrite => {
            open_at(&place.path, mode, access).map(|file| (file, None))
        }
    };
    let (file, replacing) = opened.map_err(|error| refused(&place, mode, &error))?;
    let found = check(&place, &file)?;
    let size = found.is_file().then_some(found.len());
    Ok(OpenFile {
        file,
        path: place.text,
        mode,
        replacing,
        is_kept: false,
        position: size.filter(|_| mode != Mode::Append).map(|_| 0),
        waiting: Waiting::default(),
        size: size.unwrap_or(0),
        at_once: AtOnce::Perhaps,
        lock: None,
    })
}

/// Opens what is at a path to read it whole, with what is known about it.
pub(crate) fn to_read(place: &Place) -> Result<(File, Metadata), Failed> {
    let file = open_at(&place.path, Mode::Read, Access::Usual);
    let file = file.map_err(|error| refused(place, Mode::Read, &error))?;
    let found = check(place, &file)?;
    Ok((file, found))
}

/// Fails for what was opened and is no file for this program, and gives what is known about it.
fn check(place: &Place, file: &File) -> Result<Metadata, Failed> {
    let found = file.metadata().map_err(|error| place.failed(&error))?;
    if found.is_dir() {
        return Err(place.problem(FileProblem::IsFolder));
    }
    if found.file_type().is_fifo() && !is_of_system(&place.path) {
        return Err(place.problem(FileProblem::Other(PIPE.to_owned())));
    }
    // `O_NONBLOCK` changes nothing for a file on a disk, so only other kinds ask the system to clear it.
    if found.is_file() {
        return Ok(found);
    }
    wait_again(file).map_err(|error| place.failed(&error))?;
    Ok(found)
}

/// The failure to open what is at a path.
fn refused(place: &Place, mode: Mode, error: &io::Error) -> Failed {
    let other = match place.path.metadata() {
        Ok(found) if found.file_type().is_socket() => "it is a socket and not a file",
        Ok(found) if found.file_type().is_fifo() => PIPE,
        Ok(_) | Err(_) if mode == Mode::Read => return place.failed(error),
        Ok(_) | Err(_) => return Failed::to_make("open", &place.text, error),
    };
    place.problem(FileProblem::Other(other.to_owned()))
}

/// Whether the system made the path up. The pipes there, such as `/dev/stdin`, are open already.
fn is_of_system(path: &Path) -> bool {
    path.starts_with("/dev") || path.starts_with("/proc")
}

/// Opens the file at its own path, and does not wait for a program at the other end of a pipe. One
/// that is there already becomes private, if it has to, before anything in it changes.
fn open_at(path: &Path, mode: Mode, access: Access) -> io::Result<File> {
    let is_private = access == Access::Private;
    let mut options = OpenOptions::new();
    options.mode(if is_private { PRIVATE } else { NEW_FILE });
    options.custom_flags(libc::O_NONBLOCK);
    match mode {
        Mode::Read => return options.read(true).open(path),
        Mode::Write | Mode::Replace => options.write(true).create(true).truncate(!is_private),
        Mode::Append => options.append(true).create(true),
        Mode::CreateNew => options.write(true).create_new(true),
        Mode::ReadWrite => options.read(true).write(true).create(true),
    };
    let file = options.open(path)?;
    if is_private && file.metadata()?.is_file() {
        permissions::set(&file, PRIVATE)?;
        if mode == Mode::Write {
            file.set_len(0)?;
        }
    }
    Ok(file)
}

/// Makes reading and writing wait again, which opening did not.
fn wait_again(file: &File) -> io::Result<()> {
    // SAFETY: `fcntl` with `F_GETFL` only reads the flags of an open file.
    let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
    if flags < 0 {
        return Err(io::Error::last_os_error());
    }
    if flags & libc::O_NONBLOCK == 0 {
        return Ok(());
    }
    // SAFETY: `fcntl` with `F_SETFL` only changes the flags of an open file.
    let changed =
        unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags & !libc::O_NONBLOCK) };
    if changed < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Access, Mode, open_file};
    use crate::files::problems::FileProblem;

    // [PRG-13]
    #[test]
    fn a_folder_cannot_be_opened_as_a_file() {
        let opened = open_file("/".to_owned(), Mode::Read, Access::Usual);
        assert_eq!(
            opened.err().map(|failed| failed.problem),
            Some(FileProblem::IsFolder)
        );
        let missing = open_file("/no/such/file".to_owned(), Mode::Read, Access::Usual);
        assert_eq!(
            missing.err().map(|failed| failed.problem),
            Some(FileProblem::NotFound)
        );
        let new = open_file("/no/such/file".to_owned(), Mode::Write, Access::Usual);
        assert_eq!(
            new.err().map(|failed| failed.problem),
            Some(FileProblem::NoFolder)
        );
    }
}
