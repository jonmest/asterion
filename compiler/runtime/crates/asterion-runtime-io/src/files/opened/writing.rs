//! Writing to files that are open.

use std::fs::File;
use std::io::{self, Write};
use std::mem;
use std::os::unix::fs::FileExt;
use std::path::Path;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::bytes;

use super::file::{Mode, OpenFile, at_once, with_file};
use crate::files::names;
use crate::files::problems::Failed;
use crate::files::replacing::Moment;
use crate::results;

/// How many bytes wait at most before they are written together.
const MOST_WAITING: usize = 65536;

impl OpenFile {
    /// Fails unless the file can be changed.
    fn check_write(&self, tried: &str) -> Result<(), Failed> {
        if !self.mode.can_write() || self.is_kept {
            return Err(self.wrong_mode(tried));
        }
        Ok(())
    }

    /// Lets bytes wait, if nobody else can see the file yet and there is room for them.
    fn wait_with(&mut self, bytes: &[u8]) -> Option<()> {
        let has_room = self.waiting.written.len() + bytes.len() <= MOST_WAITING;
        let can_wait = self.replacing.is_some() && !self.is_kept && has_room;
        can_wait.then(|| self.waiting.written.extend_from_slice(bytes))
    }

    /// Writes bytes where the program is, and goes on behind them.
    fn write_now(&mut self, bytes: &[u8]) -> io::Result<()> {
        match self.position {
            Some(position) => self.file.write_all_at(bytes, position)?,
            None => self.file.write_all(bytes)?,
        }
        if let Some(position) = self.position.as_mut() {
            *position += u64::try_from(bytes.len()).unwrap_or(0);
        }
        Ok(())
    }

    /// Writes the bytes that wait. If that fails, they go on waiting, so that a file that misses
    /// some of them is never kept.
    pub(super) fn write_waiting(&mut self, tried: &str) -> Result<(), Failed> {
        if self.waiting.written.is_empty() {
            return Ok(());
        }
        let waiting = mem::take(&mut self.waiting.written);
        let written = self.write_now(&waiting);
        written.map_err(|error| {
            self.waiting.written = waiting;
            self.failed(tried, &error)
        })
    }
}

/// `Files.write_part(file, bytes)`: writes all bytes.
#[must_use]
pub fn write(file: u64, bytes: u64) -> Pair {
    let bytes = bytes::to_vec(bytes);
    if at_once(file, |file| file.wait_with(&bytes)).is_some() {
        return Pair {
            value: results::ok_number(0),
            status: 0,
        };
    }
    let work = move |file: &mut OpenFile| {
        file.check_write("write")?;
        file.write_waiting("write")?;
        file.forget_read();
        if file.wait_with(&bytes).is_some() {
            return Ok(());
        }
        let written = file.write_now(&bytes);
        written.map_err(|error| file.failed("write", &error))
    };
    with_file(file, work, |()| results::ok_number(0))
}

/// `Files.write_part_at(file, position, bytes)`. The system writes everything at the end of a file with
/// the mode `Append`, wherever it is told to.
#[must_use]
pub fn write_at(file: u64, position: u64, bytes: u64) -> Pair {
    let bytes = bytes::to_vec(bytes);
    let work = move |file: &mut OpenFile| {
        file.check_write("write")?;
        if file.mode == Mode::Append {
            return Err(file.wrong_mode("write at a place in"));
        }
        file.write_waiting("write")?;
        file.forget_read();
        let written = file.file.write_all_at(&bytes, position);
        written.map_err(|error| file.failed("write", &error))
    };
    with_file(file, work, |()| results::ok_number(0))
}

/// `Files.resize(file, size)`.
#[must_use]
pub fn set_size(file: u64, size: u64) -> Pair {
    let work = move |file: &mut OpenFile| {
        file.check_write("set the size of")?;
        file.write_waiting("write")?;
        file.forget_read();
        let changed = file.file.set_len(size);
        changed.map_err(|error| file.failed("set the size of", &error))
    };
    with_file(file, work, |()| results::ok_number(0))
}

/// `Files.sync_file(file)`: waits until the content is on the disk, and the name of a file that this
/// program may have made.
#[must_use]
pub fn sync(file: u64) -> Pair {
    let work = |file: &mut OpenFile| {
        let tried = "wait for the disk with";
        file.write_waiting("write")?;
        let done = file.file.sync_all().and_then(|()| {
            if file.mode.can_write() && file.replacing.is_none() {
                sync_folder(&file.path)
            } else {
                Ok(())
            }
        });
        // A file system that cannot do this, and a pipe, are no failure.
        match done {
            Err(error)
                if !matches!(
                    error.kind(),
                    io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
                ) =>
            {
                Err(file.failed(tried, &error))
            }
            Ok(()) | Err(_) => Ok(()),
        }
    };
    with_file(file, work, |()| results::ok_number(0))
}

/// Waits until the names in the folder of a file are on the disk. A folder that cannot be read is
/// left as it is.
fn sync_folder(path: &str) -> io::Result<()> {
    let path = names::path(path).unwrap_or_default();
    let folder = path.parent().filter(|folder| *folder != Path::new(""));
    match File::open(folder.unwrap_or(Path::new("."))) {
        Ok(folder) => folder.sync_all(),
        Err(_) => Ok(()),
    }
}

/// `Files.keep_file(file, is_lasting)`: the file takes its place. If that fails, the new file is gone.
#[must_use]
pub fn keep(file: u64, is_lasting: u64) -> Pair {
    let moment = if is_lasting == 0 {
        Moment::AtOnce
    } else {
        Moment::Lasting
    };
    let work = move |file: &mut OpenFile| {
        if file.mode != Mode::Replace || file.is_kept {
            return Err(file.wrong_mode("keep"));
        }
        file.write_waiting("write")?;
        file.is_kept = true;
        match file.replacing.take() {
            Some(replacing) => replacing
                .keep(&file.file, moment)
                .map_err(|error| file.failed("replace", &error)),
            None => Ok(()),
        }
    };
    with_file(file, work, |()| results::ok_number(0))
}
