//! A file that is open, and what needs neither reading nor writing.

use std::fs::File;
use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use crate::files::facts::{self, Facts};
use crate::files::problems::{self, Failed, FileProblem};
use crate::files::replacing::Replacing;
use crate::handles::{self, Handle, HasHandle};
use crate::reactor::{self, Waited, Work};
use crate::results;

/// A file that is open.
pub(super) struct OpenFile {
    pub(super) file: File,
    pub(super) path: String,
    pub(super) mode: Mode,
    /// The place that a file of `Files.replace_file` takes with `Files.keep_file`, if it can take one.
    pub(super) replacing: Option<Replacing>,
    pub(super) is_kept: bool,
    /// Where the system reads or writes next, or `None` if it knows this itself: when it writes at
    /// the end, and in what is no file on a disk, such as a pipe.
    pub(super) position: Option<u64>,
    pub(super) waiting: Waiting,
    /// How many bytes it had when it was opened. This only says how much memory a read is worth.
    pub(super) size: u64,
    /// Whether the thread of a task reads what the system has in memory itself.
    pub(super) at_once: AtOnce,
    /// The lock that the file has.
    pub(super) lock: Option<LockKind>,
}

/// Whether the system reads from a file without waiting for a disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AtOnce {
    /// It did, or was not asked yet.
    Perhaps,
    /// This system, or the file system, has no such read. It is not asked again.
    Never,
}

/// The variants of `LockKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LockKind {
    Shared,
    Alone,
}

/// Bytes between the program and the system.
#[derive(Default)]
pub(super) struct Waiting {
    /// Bytes that were read, of which the first `used` were given to the program.
    pub(super) read: Vec<u8>,
    pub(super) used: usize,
    /// Bytes for a file that nobody else can see yet, which are written together.
    pub(super) written: Vec<u8>,
}

/// What a file is opened for: the variants of `Mode` without `Private`, which is an `Access`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Read,
    Write,
    Append,
    CreateNew,
    Replace,
    ReadWrite,
}

impl Mode {
    pub(super) fn can_read(self) -> bool {
        matches!(self, Mode::Read | Mode::ReadWrite)
    }

    pub(super) fn can_write(self) -> bool {
        self != Mode::Read
    }
}

/// Work on several threads can use an open file.
impl HasHandle for Mutex<OpenFile> {
    const HANDLE: Handle = Handle::File;
    const FIELD: u32 = 1;
}

impl OpenFile {
    pub(super) fn failed(&self, tried: &str, error: &io::Error) -> Failed {
        Failed::of(tried, &self.path, error)
    }

    /// The failure of an operation that a file was not opened for.
    pub(super) fn wrong_mode(&self, tried: &str) -> Failed {
        Failed::new(tried, &self.path, FileProblem::WrongMode)
    }

    /// Where the program is in the file, which is before the bytes that wait for it.
    pub(super) fn place(&self) -> Option<u64> {
        let left = self.waiting.read.len().saturating_sub(self.waiting.used);
        let ahead = u64::try_from(left).unwrap_or(0);
        let behind = u64::try_from(self.waiting.written.len()).unwrap_or(0);
        let position = self.position?;
        Some(position.saturating_sub(ahead).saturating_add(behind))
    }

    /// Goes back to where the program is, before the file is changed or read somewhere else.
    pub(super) fn forget_read(&mut self) {
        self.position = self.position.and(self.place());
        self.waiting.read.clear();
        self.waiting.used = 0;
    }
}

/// The message of the panic for the use of a file that was closed.
pub(super) const CLOSED: &str = "the file was closed";

/// The open file of a `File`, or `None` for one that was closed.
pub(super) fn file_of(file: u64) -> Option<Arc<Mutex<OpenFile>>> {
    handles::find(file)
}

/// Runs work on an open file on a thread for work that blocks, and makes its answer.
pub(super) fn with_file<T: Send + 'static>(
    file: u64,
    work: impl FnOnce(&mut OpenFile) -> Result<T, Failed> + Send + 'static,
    make: impl FnOnce(T) -> u64,
) -> Pair {
    let Some(file) = file_of(file) else {
        return failure::raised(CLOSED);
    };
    let work = move || work(&mut file.lock().unwrap_or_else(PoisonError::into_inner));
    problems::wait(work, make)
}

/// Runs work on an open file as [`with_file`] does, and gives back what it gave, or the answer of an operation that
/// ends without it.
pub(super) fn wait_for<T: Send + 'static>(
    file: u64,
    work: impl FnOnce(&mut OpenFile) -> Result<T, Failed> + Send + 'static,
) -> Result<T, Pair> {
    let Some(file) = file_of(file) else {
        return Err(failure::raised(CLOSED));
    };
    let work = move || work(&mut file.lock().unwrap_or_else(PoisonError::into_inner));
    match reactor::wait_blocking(Work::File, work) {
        Waited::Done(Ok(found)) => Ok(found),
        Waited::Done(Err(failed)) => Err(Pair {
            value: results::err(failed.object()),
            status: 0,
        }),
        Waited::Stopped(stop) => Err(stop),
    }
}

/// The same for work that changes the file, which a task that is cancelled does not leave.
pub(super) fn change_file(
    file: u64,
    work: impl FnOnce(&mut OpenFile) -> Result<(), Failed> + Send + 'static,
) -> Pair {
    let Some(file) = file_of(file) else {
        return failure::raised(CLOSED);
    };
    change_open(file, work)
}

/// The same for work that changes a file whose handle the caller found already.
pub(super) fn change_open(
    file: Arc<Mutex<OpenFile>>,
    work: impl FnOnce(&mut OpenFile) -> Result<(), Failed> + Send + 'static,
) -> Pair {
    let work = move || work(&mut file.lock().unwrap_or_else(PoisonError::into_inner));
    problems::change(work, |()| results::ok_number(0))
}

/// Does something with an open file that needs no work of the system, on this thread. Gives `None` if
/// the file was closed, if another task uses it at this moment, or if `work` does: then `with_file`
/// does it.
pub(super) fn at_once<T>(file: u64, work: impl FnOnce(&mut OpenFile) -> Option<T>) -> Option<T> {
    let file = file_of(file)?;
    let mut file = file.try_lock().ok()?;
    work(&mut file)
}

/// `Files.go_to(file, position)`.
#[must_use]
pub fn seek(file: u64, position: u64) -> Pair {
    let work = move |file: &mut OpenFile| {
        file.write_waiting("change the position in")?;
        file.forget_read();
        if file.position.is_some() {
            file.position = Some(position);
        }
        Ok(())
    };
    with_file(file, work, |()| results::ok_number(0))
}

/// `Files.place_in(file)`.
#[must_use]
pub fn position(file: u64) -> Pair {
    let tried = "ask for the position in";
    let work = move |file: &mut OpenFile| {
        if let Some(place) = file.place() {
            return Ok(place);
        }
        let found = file.file.metadata();
        let found = found.map_err(|error| file.failed(tried, &error))?;
        if !found.is_file() {
            let problem = FileProblem::Other("it has none".to_owned());
            return Err(Failed::new(tried, &file.path, problem));
        }
        // What is written goes to the end.
        Ok(found.len())
    };
    with_file(file, work, results::ok_number)
}

/// `Files.file_info(file)`.
#[must_use]
pub fn file_info(file: u64) -> Pair {
    let work = |file: &mut OpenFile| {
        file.write_waiting("describe")?;
        let found = file.file.metadata();
        let found = found.map_err(|error| file.failed("describe", &error))?;
        Ok(Facts::of(&found))
    };
    with_file(file, work, |facts| facts::object(&facts))
}

/// `Files.close_file(file)`. Closing a file that was closed is a panic.
#[must_use]
pub fn close(file: u64) -> Pair {
    if handles::close::<Mutex<OpenFile>>(file).is_some() {
        results::unit()
    } else {
        failure::raised(CLOSED)
    }
}

/// Closes the file of a `Held` if it is open, when the last reference to that went.
pub fn unused(held: u64) {
    drop(handles::take_back::<Mutex<OpenFile>>(held));
}
