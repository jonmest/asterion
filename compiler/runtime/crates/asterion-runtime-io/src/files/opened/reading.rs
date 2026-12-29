//! Reading of files that are open.

use std::fs::File;
use std::io::Read;
use std::mem;
use std::os::unix::fs::FileExt;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{bytes, text};

use super::file::{OpenFile, at_once, wait_for, with_file};
use crate::files::problems::{self, Failed, FileProblem};
use crate::results;

/// The most that one read of the system takes.
const PART: usize = 1 << 20;

/// What `read_line` reads of the system at a time.
const LINE_PART: usize = 65536;

/// What a read takes at a time from a file whose size says nothing.
const UNKNOWN_PART: usize = 4096;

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

impl OpenFile {
    /// Reads up to `count` bytes of the system.
    fn read_part(&mut self, count: usize) -> Result<Vec<u8>, Failed> {
        if !self.mode.can_read() {
            return Err(self.wrong_mode("read"));
        }
        let most = self.position.map_or(PART, |at| useful(&self.file, at));
        let mut part = vec![0; count.min(PART).min(most)];
        let found = match self.position {
            Some(position) => self.file.read_at(&mut part, position),
            None => self.file.read(&mut part),
        };
        let found = found.map_err(|error| self.failed("read", &error))?;
        if let Some(position) = self.position.as_mut() {
            *position += u64::try_from(found).unwrap_or(0);
        }
        part.truncate(found);
        Ok(part)
    }

    /// The bytes that wait for the program.
    fn left(&self) -> &[u8] {
        let left = self.waiting.read.get(self.waiting.used..);
        left.unwrap_or_default()
    }

    /// Takes up to `count` of the bytes that wait, if there are some.
    fn take(&mut self, count: usize) -> Option<Vec<u8>> {
        if self.waiting.used == 0 && count >= self.waiting.read.len() {
            let all = mem::take(&mut self.waiting.read);
            return (!all.is_empty() || count == 0).then_some(all);
        }
        let left = self.left();
        let taken = left.get(..count.min(left.len()))?.to_vec();
        self.waiting.used += taken.len();
        (!taken.is_empty() || count == 0).then_some(taken)
    }

    /// Takes the next line of the bytes that wait, if the whole line does.
    fn take_line(&mut self) -> Option<Vec<u8>> {
        let end = self.left().iter().position(|byte| *byte == b'\n')?;
        let mut line = self.take(end + 1)?;
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        Some(line)
    }

    /// Reads up to `count` bytes for the program, unless some wait for it. Gives whether the file is at its end.
    fn fill(&mut self, count: usize) -> Result<bool, Failed> {
        if !self.left().is_empty() {
            return Ok(false);
        }
        let part = self.read_part(count)?;
        let is_over = part.is_empty();
        self.waiting.read = part;
        self.waiting.used = 0;
        Ok(is_over)
    }

    /// Reads until a whole line waits for the program. Gives whether the file ended before that.
    fn fill_line(&mut self) -> Result<bool, Failed> {
        let mut looked = 0;
        loop {
            let new = self.left().get(looked..).unwrap_or_default();
            if new.contains(&b'\n') {
                return Ok(false);
            }
            looked = self.left().len();
            let part = self.read_part(LINE_PART)?;
            if part.is_empty() {
                return Ok(true);
            }
            self.waiting.read.drain(..self.waiting.used);
            self.waiting.used = 0;
            self.waiting.read.extend(part);
        }
    }
}

/// `Files.read_part(file, count)`. The task takes the bytes itself, so what came after it was cancelled waits for the
/// next one: a pipe gives each byte once.
#[must_use]
pub fn read(file: u64, count: u64) -> Pair {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let made = |bytes: &[u8]| Pair {
        value: results::ok_object(bytes::array(bytes)),
        status: 0,
    };
    loop {
        if let Some(bytes) = at_once(file, |file| {
            file.mode.can_read().then(|| file.take(count)).flatten()
        }) {
            return made(&bytes);
        }
        match wait_for(file, move |file| file.fill(count)) {
            Ok(false) => {}
            Ok(true) => return made(&[]),
            Err(answer) => return answer,
        }
    }
}

/// `Files.next_line(file)`: the next line without its line end, or `None` at the end. The task takes it itself, as in
/// [`read`]. A line that was read already needs no other thread, which would take longer than the line.
#[must_use]
pub fn read_line(file: u64) -> Pair {
    let mut is_over = false;
    loop {
        if let Some(line) = at_once(file, |file| {
            let line = file.take_line();
            if line.is_none() && !is_over {
                return None;
            }
            // The last line may have no end.
            let line = line.or_else(|| file.take(usize::MAX));
            Some(as_text(file, line))
        }) {
            return Pair {
                value: problems::answer(line, line_object),
                status: 0,
            };
        }
        match wait_for(file, OpenFile::fill_line) {
            Ok(ended) => is_over = ended,
            Err(answer) => return answer,
        }
    }
}

fn as_text(file: &OpenFile, line: Option<Vec<u8>>) -> Result<Option<String>, Failed> {
    let text = line.map(String::from_utf8).transpose();
    text.map_err(|_| Failed::new("read a line of", &file.path, FileProblem::NotText))
}

fn line_object(line: Option<String>) -> u64 {
    match line {
        Some(line) => results::ok_object(text::some_object(text::new(&line))),
        None => results::ok_object(text::none()),
    }
}

/// `Files.read_part_at(file, position, count)`.
#[must_use]
pub fn read_at(file: u64, position: u64, count: u64) -> Pair {
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    let work = move |file: &mut OpenFile| {
        if !file.mode.can_read() {
            return Err(file.wrong_mode("read"));
        }
        let mut part = vec![0; count.min(PART).min(useful(&file.file, position))];
        let found = file.file.read_at(&mut part, position);
        part.truncate(found.map_err(|error| file.failed("read", &error))?);
        Ok(part)
    };
    with_file(file, work, |bytes| results::ok_object(bytes::array(&bytes)))
}
