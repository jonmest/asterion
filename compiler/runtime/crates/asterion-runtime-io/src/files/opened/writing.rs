//! Writing to files that are open.

use std::fs::File;
use std::io::{self, Write};
use std::mem;
use std::os::unix::fs::FileExt;
use std::path::Path;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::bytes;

use asterion_runtime_panics::failure;

use super::file::{Mode, OpenFile, change_file, change_open, file_of};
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
        let has_room = self.waiting.written.len().saturating_add(bytes.len()) <= MOST_WAITING;
        let can_wait = self.replacing.is_some() && !self.is_kept && has_room;
        can_wait.then(|| self.waiting.written.extend_from_slice(bytes))
    }

    /// The same for bytes that are still in an array of `u8`.
    fn wait_with_array(&mut self, bytes: u64) -> Option<()> {
        let length = bytes::len(bytes);
        let has_room = self.waiting.written.len().saturating_add(length) <= MOST_WAITING;
        let can_wait = self.replacing.is_some() && !self.is_kept && has_room;
        can_wait.then(|| bytes::append_to_vec(bytes, &mut self.waiting.written))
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
        match self.write_now(&waiting) {
            Ok(()) => {
                let mut waiting = waiting;
                waiting.clear();
                self.waiting.written = waiting;
                Ok(())
            }
            Err(error) => {
                self.waiting.written = waiting;
                Err(self.failed(tried, &error))
            }
        }
    }
}

/// `Files.write_part(file, bytes)`: writes all bytes.
#[must_use]
pub fn write(file: u64, bytes: u64) -> Pair {
    let Some(handle) = file_of(file) else {
        return failure::raised(super::file::CLOSED);
    };
    if let Ok(mut opened) = handle.try_lock()
        && opened.wait_with_array(bytes).is_some()
    {
        return Pair {
            value: results::ok_number(0),
            status: 0,
        };
    }
    let bytes = bytes::to_vec(bytes);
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
    change_open(handle, work)
}

/// `Files.write_part_at(file, position, bytes)`. The system writes everything at the end of a file with
/// the mode `Append`, wherever it is told to.
#[must_use]
pub fn write_at(file: u64, position: u64, bytes: u64) -> Pair {
    let Some(handle) = file_of(file) else {
        return failure::raised(super::file::CLOSED);
    };
    let refused = match handle.try_lock() {
        Ok(opened) => opened
            .check_write("write")
            .and_then(|()| match opened.mode {
                Mode::Append => Err(opened.wrong_mode("write at a place in")),
                _ => Ok(()),
            })
            .err(),
        Err(_) => None,
    };
    if let Some(failed) = refused {
        return change_open(handle, move |_| Err(failed));
    }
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
    change_open(handle, work)
}

/// `Files.resize(file, size)`.
#[must_use]
pub fn set_size(file: u64, size: u64) -> Pair {
    let work = move |file: &mut OpenFile| {
        file.check_write("set the size of")?;
        file.write_waiting("write")?;
        file.forget_read();
        // Rust has words of its own for a size that the system cannot be asked for.
        let changed = match i64::try_from(size) {
            Ok(_) => file.file.set_len(size),
            Err(_) => Err(io::Error::from_raw_os_error(libc::EINVAL)),
        };
        changed.map_err(|error| file.failed("set the size of", &error))
    };
    change_file(file, work)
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
    change_file(file, work)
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
    change_file(file, work)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use asterion_runtime_objects::objects;
    use asterion_runtime_values::bytes;

    use super::super::file::Mode;
    use super::super::opening::open_file;
    use crate::files::permissions::Access;

    // [PRG-13]
    #[test]
    fn the_bytes_of_a_kept_file_reuse_the_buffer_that_waits() {
        let folder = env::temp_dir().join(format!("asterion-writing-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("file");
        let mut file = open_file(
            path.to_str().unwrap().to_owned(),
            Mode::Replace,
            Access::Usual,
        )
        .unwrap_or_else(|failed| panic!("{:?}", failed.problem));
        let bytes = vec![b'a'; 1000];
        assert!(file.wait_with(&bytes).is_some());
        file.write_waiting("write").unwrap();
        let room = file.waiting.written.capacity();
        assert!(room >= bytes.len());
        assert!(file.wait_with(&bytes).is_some());
        assert_eq!(file.waiting.written.capacity(), room);
        file.write_waiting("write").unwrap();
        drop(file);
        fs::remove_dir_all(folder).unwrap();
    }

    // [PRG-13]
    #[test]
    fn bytes_of_an_array_wait_without_a_temporary_vector() {
        let folder = env::temp_dir().join(format!("asterion-writing-array-{}", process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("file");
        let mut file = open_file(
            path.to_str().unwrap().to_owned(),
            Mode::Replace,
            Access::Usual,
        )
        .unwrap_or_else(|failed| panic!("{:?}", failed.problem));
        let first = bytes::array(&[1, 2, 3]);
        assert!(file.wait_with_array(first).is_some());
        objects::release(first);
        assert_eq!(file.waiting.written, vec![1, 2, 3]);
        let room = file.waiting.written.capacity();
        let second = bytes::array(&[4, 5]);
        assert!(file.wait_with_array(second).is_some());
        objects::release(second);
        assert_eq!(file.waiting.written, vec![1, 2, 3, 4, 5]);
        assert_eq!(file.waiting.written.capacity(), room);
        file.write_waiting("write").unwrap();
        drop(file);
        fs::remove_dir_all(folder).unwrap();
    }
}
