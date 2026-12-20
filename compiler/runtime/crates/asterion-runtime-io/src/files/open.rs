//! Files that are open: opening, reading, writing, and closing them.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::memory;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::bytes;
use asterion_runtime_values::text;

use super::problems::{self, Call, FileProblem};
use crate::reactor;
use crate::results;

/// The most that one read of the system takes.
const PART: usize = 1 << 20;

/// What `read_line` reads of the system at a time.
const LINE_PART: usize = 65536;

/// A file that is open.
struct OpenFile {
    file: File,
    path: String,
    can_read: bool,
    /// Where the system reads or writes next, or `None` if it writes at the end.
    position: Option<u64>,
    /// Bytes that were read for `read_line` and not used yet.
    bytes: Vec<u8>,
}

/// The files that are open, by their number.
static OPEN: Mutex<BTreeMap<u64, Shared>> = Mutex::new(BTreeMap::new());

/// An open file that work on several threads can use.
type Shared = Arc<Mutex<OpenFile>>;

/// The last number that a file got.
static LAST: AtomicU64 = AtomicU64::new(0);

/// What a file is opened for: the variants of `Mode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Read,
    Write,
    Append,
    CreateNew,
}

/// A failure of the work on a file.
struct Failed {
    path: String,
    problem: FileProblem,
}

/// `Files.open(path, mode)`.
#[must_use]
pub fn open(path: u64, mode: u64) -> Pair {
    let path = text::string(path);
    let mode = mode_of(mode);
    let given = path.clone();
    let opened = reactor::wait_blocking(move || open_file(given, mode));
    results::answer(opened, |result| match result {
        Ok(file) => {
            let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
            let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
            open.insert(number, Arc::new(Mutex::new(file)));
            results::ok_number(number)
        }
        Err(problem) => results::err(results::error(&path, problem.object())),
    })
}

fn mode_of(mode: u64) -> Mode {
    match Shape::from_word(memory::read(mode, SHAPE)).map(|shape| shape.tag) {
        Some(1) => Mode::Write,
        Some(2) => Mode::Append,
        Some(3) => Mode::CreateNew,
        Some(_) | None => Mode::Read,
    }
}

/// Opens a file as Node does with the flags `r`, `w`, `a`, and `wx`. A folder is `IsFolder`.
fn open_file(path: String, mode: Mode) -> Result<OpenFile, FileProblem> {
    let mut options = OpenOptions::new();
    match mode {
        Mode::Read => options.read(true),
        Mode::Write => options.write(true).create(true).truncate(true),
        Mode::Append => options.append(true).create(true),
        Mode::CreateNew => options.write(true).create_new(true),
    };
    let call = Call {
        name: "open",
        path: Some(&path),
        to: None,
    };
    let file = options
        .open(&path)
        .map_err(|error| problems::of(&error, call))?;
    let folder = file.metadata().map(|found| found.is_dir());
    if folder.map_err(|error| problems::of(&error, call))? {
        return Err(FileProblem::IsFolder);
    }
    Ok(OpenFile {
        file,
        path,
        can_read: mode == Mode::Read,
        position: (mode != Mode::Append).then_some(0),
        bytes: Vec::new(),
    })
}

/// The open file with a number. Panics for a file that was closed.
fn file_of(number: u64) -> Shared {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    match open.get(&number) {
        Some(file) => Arc::clone(file),
        None => failure::panic("the file was closed"),
    }
}

/// Runs work on an open file on a thread for work that blocks, and makes its answer.
fn with_file<T: Send + 'static>(
    number: u64,
    work: impl FnOnce(&mut OpenFile) -> Result<T, Failed> + Send + 'static,
    make: impl FnOnce(T) -> u64,
) -> Pair {
    let file = file_of(number);
    let waited = reactor::wait_blocking(move || {
        let mut file = file.lock().unwrap_or_else(PoisonError::into_inner);
        work(&mut file)
    });
    results::answer(waited, |result| match result {
        Ok(value) => make(value),
        Err(failed) => results::err(results::error(&failed.path, failed.problem.object())),
    })
}

/// The problem of an error of a read or a write, which names no path.
fn failed(file: &OpenFile, name: &'static str, error: &io::Error) -> Failed {
    let call = Call {
        name,
        path: None,
        to: None,
    };
    Failed {
        path: file.path.clone(),
        problem: problems::of(error, call),
    }
}

/// Reads up to `count` bytes of the system into the bytes that wait. Gives back how many came.
fn fill(file: &mut OpenFile, count: usize) -> Result<usize, Failed> {
    if !file.can_read {
        let refused = io::Error::from_raw_os_error(libc::EBADF);
        return Err(failed(file, "read", &refused));
    }
    let mut part = vec![0; count.min(PART)];
    let position = file.position.unwrap_or(0);
    let found = file.file.read_at(&mut part, position);
    let found = found.map_err(|error| failed(file, "read", &error))?;
    file.position = Some(position + u64::try_from(found).unwrap_or(0));
    file.bytes.extend(part.get(..found).unwrap_or_default());
    Ok(found)
}

/// Takes up to `count` of the bytes that wait.
fn take(file: &mut OpenFile, count: usize) -> Vec<u8> {
    let count = count.min(file.bytes.len());
    file.bytes.drain(..count).collect()
}

/// `Files.read(file, count)`.
#[must_use]
pub fn read(number: u64, count: u64) -> Pair {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let work = move |file: &mut OpenFile| {
        if file.bytes.is_empty() {
            return read_direct(file, count);
        }
        Ok(take(file, count))
    };
    with_file(number, work, |bytes| {
        results::ok_object(bytes::array(&bytes))
    })
}

/// Reads up to `count` bytes when none wait in the file, without copying them again.
fn read_direct(file: &mut OpenFile, count: usize) -> Result<Vec<u8>, Failed> {
    if count == 0 {
        return Ok(Vec::new());
    }
    if !file.can_read {
        let refused = io::Error::from_raw_os_error(libc::EBADF);
        return Err(failed(file, "read", &refused));
    }
    let mut part = vec![0; count.min(PART)];
    let position = file.position.unwrap_or(0);
    let found = file.file.read_at(&mut part, position);
    let found = found.map_err(|error| failed(file, "read", &error))?;
    file.position = Some(position + u64::try_from(found).unwrap_or(0));
    part.truncate(found);
    Ok(part)
}

/// `Files.read_line(file)`: the next line without its line end, or `None` at the end.
#[must_use]
pub fn read_line(number: u64) -> Pair {
    let work = |file: &mut OpenFile| {
        let mut end = file.bytes.iter().position(|byte| *byte == b'\n');
        while end.is_none() {
            let from = file.bytes.len();
            if fill(file, LINE_PART)? == 0 {
                break;
            }
            let found = file.bytes.get(from..).unwrap_or_default();
            end = found
                .iter()
                .position(|byte| *byte == b'\n')
                .map(|at| at + from);
        }
        if end.is_none() && file.bytes.is_empty() {
            return Ok(None);
        }
        let mut line = take(file, end.map_or(file.bytes.len(), |end| end + 1));
        if end.is_some() {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        match String::from_utf8(line) {
            Ok(text) => Ok(Some(text)),
            Err(_) => Err(Failed {
                path: file.path.clone(),
                problem: FileProblem::NotText,
            }),
        }
    };
    with_file(number, work, |line| match line {
        Some(line) => results::ok_object(text::some_object(text::new(&line))),
        None => results::ok_object(text::none()),
    })
}

/// `Files.write(file, bytes)`: writes all bytes.
#[must_use]
pub fn write(number: u64, bytes: u64) -> Pair {
    let bytes = bytes::to_vec(bytes);
    let work = move |file: &mut OpenFile| {
        if file.can_read {
            let refused = io::Error::from_raw_os_error(libc::EBADF);
            return Err(failed(file, "write", &refused));
        }
        let written = match file.position {
            Some(position) => file.file.write_all_at(&bytes, position),
            None => file.file.write_all(&bytes),
        };
        written.map_err(|error| failed(file, "write", &error))?;
        if let Some(position) = file.position.as_mut() {
            *position += u64::try_from(bytes.len()).unwrap_or(0);
        }
        Ok(())
    };
    with_file(number, work, |()| results::ok_number(0))
}

/// `Files.seek(file, position)`.
#[must_use]
pub fn seek(number: u64, position: u64) -> Pair {
    let work = move |file: &mut OpenFile| {
        file.bytes.clear();
        if file.position.is_some() {
            file.position = Some(position);
        }
        Ok(())
    };
    with_file(number, work, |()| results::ok_number(0))
}

/// `Files.close(file)`. Closing a file that was closed is a panic.
pub fn close(number: u64) {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    if removed.is_none() {
        failure::panic("the file was closed");
    }
}

#[cfg(test)]
mod tests {
    use super::{Mode, open_file};
    use crate::files::problems::FileProblem;

    #[test]
    fn a_folder_cannot_be_opened_as_a_file() {
        let opened = open_file("/".to_owned(), Mode::Read);
        assert!(matches!(opened, Err(FileProblem::IsFolder)));
        let missing = open_file("/no/such/file".to_owned(), Mode::Read);
        assert!(matches!(missing, Err(FileProblem::NotFound)));
    }
}
