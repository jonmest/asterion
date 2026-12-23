//! Files that are open: opening, reading, writing, and closing them.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::sync::{Arc, Mutex, PoisonError};

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::failure;
use asterion_runtime_values::bytes;
use asterion_runtime_values::{text, values};

use super::permissions::{self, Access, NEW_FILE, PRIVATE};
use super::problems::{self, Call, Failed, FileProblem};
use super::replacing::{self, Replacing};
use crate::handles::{self, Handle};
use crate::reactor::{self, Work};
use crate::results;

/// The most that one read of the system takes.
const PART: usize = 1 << 20;

/// The position of the variant `Private` of `Mode`.
const PRIVATE_MODE: u16 = 5;

/// What `read_line` reads of the system at a time.
const LINE_PART: usize = 65536;

/// What a read takes at a time from a file whose size says nothing.
const UNKNOWN_PART: usize = 4096;

/// A file that is open.
struct OpenFile {
    file: File,
    path: String,
    mode: Mode,
    /// The place that a file with the mode `Replace` takes with `keep`, if it can take one.
    replacing: Option<Replacing>,
    is_kept: bool,
    /// Where the system reads or writes next, or `None` if it knows this itself: when it writes at
    /// the end, and in what is no file on a disk, such as a pipe.
    position: Option<u64>,
    /// Bytes that were read for `read_line` and not used yet.
    bytes: Vec<u8>,
}

/// The files that are open, by their number.
static OPEN: Mutex<BTreeMap<u64, Shared>> = Mutex::new(BTreeMap::new());

/// An open file that work on several threads can use.
type Shared = Arc<Mutex<OpenFile>>;

/// What a file is opened for: the variants of `Mode` without `Private`, which is an `Access`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Read,
    Write,
    Append,
    CreateNew,
    Replace,
}

/// `Files.open(path, mode)`.
#[must_use]
pub fn open(path: u64, mode: u64) -> Pair {
    let path = text::string(path);
    let (mode, access) = mode_of(mode);
    let given = path.clone();
    let opened = reactor::wait_blocking(Work::File, move || open_file(given, mode, access));
    results::answer(opened, |result| match result {
        Ok(file) => {
            let number = handles::number(Handle::File);
            let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
            open.insert(number, Arc::new(Mutex::new(file)));
            let held = handles::held(Handle::File, number);
            results::ok_object(values::fields(0, &[number, held], 0b10))
        }
        Err(problem) => results::err(results::error(&path, problem.object())),
    })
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
        Some(4) => Mode::Replace,
        Some(_) | None => Mode::Read,
    };
    (mode, access)
}

/// Opens a file as Node does with the flags `r`, `w`, `a`, and `wx`. A folder is `IsFolder`.
fn open_file(path: String, mode: Mode, access: Access) -> Result<OpenFile, FileProblem> {
    let call = Call {
        name: "open",
        path: Some(&path),
        to: None,
    };
    let opened = match mode {
        Mode::Replace => replacing::open(&path, access),
        Mode::Read | Mode::Write | Mode::Append | Mode::CreateNew => {
            open_at(&path, mode, access).map(|file| (file, None))
        }
    };
    let (file, replacing) = opened.map_err(|error| problems::of(&error, call))?;
    let found = file
        .metadata()
        .map_err(|error| problems::of(&error, call))?;
    if found.is_dir() {
        return Err(FileProblem::IsFolder);
    }
    Ok(OpenFile {
        file,
        path,
        mode,
        replacing,
        is_kept: false,
        position: (mode != Mode::Append && found.is_file()).then_some(0),
        bytes: Vec::new(),
    })
}

/// Opens the file at its own path. One that is there already becomes private, if it has to, before
/// anything in it changes.
fn open_at(path: &str, mode: Mode, access: Access) -> io::Result<File> {
    let is_private = access == Access::Private;
    let mut options = OpenOptions::new();
    options.mode(if is_private { PRIVATE } else { NEW_FILE });
    match mode {
        Mode::Read => return options.read(true).open(path),
        Mode::Write | Mode::Replace => options.write(true).create(true).truncate(!is_private),
        Mode::Append => options.append(true).create(true),
        Mode::CreateNew => options.write(true).create_new(true),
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

/// The message of the panic for the use of a file that was closed.
const CLOSED: &str = "the file was closed";

/// The open file of a `File`, or `None` for one that was closed.
fn file_of(file: u64) -> Option<Shared> {
    let number = objects::field(file, 0);
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.get(&number).map(Arc::clone)
}

/// Runs work on an open file on a thread for work that blocks, and makes its answer.
fn with_file<T: Send + 'static>(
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

/// The failure of an operation that a file was not opened for.
fn wrong_mode(file: &OpenFile) -> Failed {
    Failed {
        path: file.path.clone(),
        problem: FileProblem::WrongMode,
    }
}

/// How many bytes are worth asking for at `position`: one more than are left, so that a small file
/// needs only a small part of the memory. A size of zero can also be that of a file that the system
/// makes up while it is read, such as those in `/proc`.
fn useful(file: &File, position: u64) -> usize {
    let Ok(found) = file.metadata() else {
        return PART;
    };
    match usize::try_from(found.len().saturating_sub(position)) {
        Ok(0) => UNKNOWN_PART,
        Ok(left) => left.saturating_add(1),
        Err(_) => PART,
    }
}

/// Reads up to `count` bytes of the system.
fn read_part(file: &mut OpenFile, count: usize) -> Result<Vec<u8>, Failed> {
    if file.mode != Mode::Read {
        return Err(wrong_mode(file));
    }
    let most = file.position.map_or(PART, |at| useful(&file.file, at));
    let mut part = vec![0; count.min(PART).min(most)];
    let found = match file.position {
        Some(position) => file.file.read_at(&mut part, position),
        None => file.file.read(&mut part),
    };
    let found = found.map_err(|error| failed(file, "read", &error))?;
    if let Some(position) = file.position.as_mut() {
        *position += u64::try_from(found).unwrap_or(0);
    }
    part.truncate(found);
    Ok(part)
}

/// Takes up to `count` of the bytes that wait.
fn take(file: &mut OpenFile, count: usize) -> Vec<u8> {
    let count = count.min(file.bytes.len());
    file.bytes.drain(..count).collect()
}

/// `Files.read(file, count)`.
#[must_use]
pub fn read(file: u64, count: u64) -> Pair {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let work = move |file: &mut OpenFile| {
        if count > 0 && file.bytes.is_empty() {
            return read_part(file, count);
        }
        Ok(take(file, count))
    };
    with_file(file, work, |bytes| results::ok_object(bytes::array(&bytes)))
}

/// `Files.read_line(file)`: the next line without its line end, or `None` at the end.
#[must_use]
pub fn read_line(file: u64) -> Pair {
    let work = |file: &mut OpenFile| {
        let mut end = file.bytes.iter().position(|byte| *byte == b'\n');
        while end.is_none() {
            let from = file.bytes.len();
            let part = read_part(file, LINE_PART)?;
            if part.is_empty() {
                break;
            }
            let found = part.iter().position(|byte| *byte == b'\n');
            end = found.map(|at| at + from);
            file.bytes.extend(part);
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
    with_file(file, work, |line| match line {
        Some(line) => results::ok_object(text::some_object(text::new(&line))),
        None => results::ok_object(text::none()),
    })
}

/// `Files.write(file, bytes)`: writes all bytes.
#[must_use]
pub fn write(file: u64, bytes: u64) -> Pair {
    let bytes = bytes::to_vec(bytes);
    let work = move |file: &mut OpenFile| {
        if file.mode == Mode::Read || file.is_kept {
            return Err(wrong_mode(file));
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
    with_file(file, work, |()| results::ok_number(0))
}

/// `Files.seek(file, position)`.
#[must_use]
pub fn seek(file: u64, position: u64) -> Pair {
    let work = move |file: &mut OpenFile| {
        file.bytes.clear();
        if file.position.is_some() {
            file.position = Some(position);
        }
        Ok(())
    };
    with_file(file, work, |()| results::ok_number(0))
}

/// `Files.keep(file)`: the file takes its place. If that fails, the new file is gone.
#[must_use]
pub fn keep(file: u64) -> Pair {
    let work = |file: &mut OpenFile| {
        if file.mode != Mode::Replace || file.is_kept {
            return Err(wrong_mode(file));
        }
        file.is_kept = true;
        match file.replacing.take() {
            Some(replacing) => replacing
                .keep(&file.file)
                .map_err(|error| failed(file, "rename", &error)),
            None => Ok(()),
        }
    };
    with_file(file, work, |()| results::ok_number(0))
}

/// `Files.close(file)`. Closing a file that was closed is a panic.
#[must_use]
pub fn close(file: u64) -> Pair {
    if remove(objects::field(file, 0)) {
        results::unit()
    } else {
        failure::raised(CLOSED)
    }
}

/// Closes the file with a number if it is open, when the last reference to its `File` went.
pub fn unused(number: u64) {
    remove(number);
}

/// Closes the file with a number, and says whether it was open.
fn remove(number: u64) -> bool {
    let removed = OPEN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&number);
    removed.is_some()
}

#[cfg(test)]
mod tests {
    use super::{Access, Mode, open_file};
    use crate::files::problems::FileProblem;

    #[test]
    fn a_folder_cannot_be_opened_as_a_file() {
        let opened = open_file("/".to_owned(), Mode::Read, Access::Usual);
        assert!(matches!(opened, Err(FileProblem::IsFolder)));
        let missing = open_file("/no/such/file".to_owned(), Mode::Read, Access::Usual);
        assert!(matches!(missing, Err(FileProblem::NotFound)));
    }
}
