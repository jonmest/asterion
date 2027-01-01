//! The input and the outputs of a program that runs.

use std::io::PipeReader;
use std::mem;
use std::os::fd::OwnedFd;
use std::process::Child as Started;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::io::AsyncWriteExt;
use tokio::net::unix::pipe::{Receiver, Sender};
use tokio::sync::{Mutex as Lock, OwnedMutexGuard};

use super::child::Child;
use super::problems::Problem;
use crate::machine::filling::{self, Room};
use crate::race;
use crate::reactor;

/// The most that one read of the system takes, which is what a pipe holds.
const PART: usize = 65536;

/// One of the two outputs of a program.
#[derive(Debug, Clone, Copy)]
pub(super) enum Which {
    Output,
    Errors,
}

/// The input and the outputs of a program. An output that is not kept has ended.
pub(super) struct Pipes {
    pub(super) input: Input,
    output: Lock<Output>,
    errors: Lock<Output>,
}

impl Pipes {
    /// Takes the pipes of a program that was started.
    pub(super) fn of(started: &mut Started) -> Pipes {
        // The pipes belong to the reactor, which this thread is none of.
        let _reactor = reactor::tokio().enter();
        let input = started.stdin.take().map(OwnedFd::from);
        let output = started.stdout.take().map(OwnedFd::from);
        let errors = started.stderr.take().map(OwnedFd::from);
        Pipes {
            input: Input {
                pipe: Arc::new(Lock::new(
                    input.and_then(|input| Sender::from_owned_fd(input).ok()),
                )),
                has_ended: AtomicBool::new(false),
            },
            output: Lock::new(Output::of(output)),
            errors: Lock::new(Output::of(errors)),
        }
    }

    /// One of the two outputs.
    pub(super) fn output_of(&self, which: Which) -> &Lock<Output> {
        match which {
            Which::Output => &self.output,
            Which::Errors => &self.errors,
        }
    }

    /// Whether a program has a pipe for an output to read from.
    pub(super) fn has_output(&self, which: Which) -> bool {
        match self.output_of(which).try_lock() {
            Ok(output) => output.pipe.is_some(),
            Err(_) => true,
        }
    }

    /// The input of the first and the output of the last of several programs, and the errors of all
    /// of them, which `errors` gives.
    pub(super) fn joined(first: Pipes, last: Pipes, errors: PipeReader) -> Pipes {
        let _reactor = reactor::tokio().enter();
        Pipes {
            input: first.input,
            output: last.output,
            errors: Lock::new(Output::of(Some(OwnedFd::from(errors)))),
        }
    }
}

/// The input of a program, until it is closed.
pub(super) struct Input {
    pipe: Arc<Lock<Option<Sender>>>,
    has_ended: AtomicBool,
}

impl Input {
    /// Writes the first input, ahead of every later `write`, without waiting for it.
    pub(super) fn begin(&self, bytes: Vec<u8>, child: &Arc<Child>) {
        if bytes.is_empty() {
            return;
        }
        // Nobody else has the pipe yet.
        let Ok(mut pipe) = Arc::clone(&self.pipe).try_lock_owned() else {
            return;
        };
        let child = Arc::clone(child);
        reactor::begin(async move {
            // A program need not read its input.
            write_all(&mut pipe, &bytes, &child).await.ok();
        });
    }

    /// Writes more input, and waits until the system has all of it.
    pub(super) async fn write(&self, bytes: &[u8], child: &Child) -> Result<(), Problem> {
        if self.has_ended.load(Ordering::Acquire) {
            return Err(Problem::InputEnded);
        }
        let mut pipe = Arc::clone(&self.pipe).lock_owned().await;
        write_all(&mut pipe, bytes, child).await
    }

    /// Closes the input after what was written, without waiting for it: the program may read only
    /// when someone reads its output.
    pub(super) fn end(&self) {
        if self.has_ended.swap(true, Ordering::AcqRel) {
            return;
        }
        let pipe = Arc::clone(&self.pipe);
        reactor::begin(async move {
            *pipe.lock().await = None;
        });
    }
}

async fn write_all(
    pipe: &mut OwnedMutexGuard<Option<Sender>>,
    bytes: &[u8],
    child: &Child,
) -> Result<(), Problem> {
    let Some(sender) = pipe.as_mut() else {
        return Err(Problem::InputEnded);
    };
    if let Some(Ok(())) = race::unless(sender.write_all(bytes), child.gone()).await {
        return Ok(());
    }
    **pipe = None;
    Err(Problem::InputEnded)
}

/// There are more bytes than are kept.
pub(super) struct TooMuch;

/// An output of a program.
pub(super) struct Output {
    /// `None` once it has ended.
    pipe: Option<Receiver>,
    room: Room,
    /// Bytes that came and were not given to the program yet.
    bytes: Vec<u8>,
    /// How many of the first bytes the program already got.
    start: usize,
}

impl Output {
    fn of(pipe: Option<OwnedFd>) -> Output {
        Output {
            pipe: pipe.and_then(|pipe| Receiver::from_owned_fd(pipe).ok()),
            room: Room::new(),
            bytes: Vec::new(),
            start: 0,
        }
    }

    fn unread(&self) -> &[u8] {
        self.bytes.get(self.start..).unwrap_or_default()
    }

    /// Waits for more bytes, and says whether some came. The output ends when everyone who could
    /// write to it has closed it, or when nothing of the program is left: a process that went away
    /// to a session of its own may keep it open for ever.
    async fn more(&mut self, child: &Child) -> bool {
        let Some(pipe) = self.pipe.as_mut() else {
            return false;
        };
        let next = filling::next(pipe, &mut self.room, usize::MAX);
        let part = match race::unless(next, child.gone()).await {
            Some(part) => part.unwrap_or_default(),
            None => left_over(pipe),
        };
        if part.is_empty() {
            self.pipe = None;
            return false;
        }
        if self.unread().is_empty() {
            self.start = 0;
            self.bytes = part;
        } else {
            self.bytes.extend(part);
        }
        true
    }

    /// The next bytes, at most `count`, and none at the end.
    pub(super) async fn read(&mut self, count: usize, child: &Child) -> Vec<u8> {
        if count > 0 && self.unread().is_empty() {
            self.more(child).await;
        }
        self.take(count)
    }

    /// Everything until the end, or `None` as soon as it is more than `most` bytes.
    pub(super) async fn all(&mut self, most: u64, child: &Child) -> Option<Vec<u8>> {
        loop {
            if u64::try_from(self.unread().len()).unwrap_or(u64::MAX) > most {
                return None;
            }
            if !self.more(child).await {
                return Some(self.take(usize::MAX));
            }
        }
    }

    /// Waits for more bytes unless more than `most` are kept already, and says whether some came.
    pub(super) async fn keep(&mut self, most: u64, child: &Child) -> Result<bool, TooMuch> {
        if u64::try_from(self.unread().len()).unwrap_or(u64::MAX) > most {
            return Err(TooMuch);
        }
        Ok(self.more(child).await)
    }

    fn take(&mut self, count: usize) -> Vec<u8> {
        let length = self.unread().len();
        if count >= length {
            if self.start > 0 {
                self.bytes.drain(..self.start);
                self.start = 0;
            }
            return mem::take(&mut self.bytes);
        }
        let taken = self.unread().get(..count).unwrap_or_default().to_vec();
        self.start = self.start.saturating_add(taken.len());
        if self.start >= 4096 && self.start.saturating_mul(2) >= self.bytes.len() {
            self.bytes.drain(..self.start);
            self.start = 0;
        }
        taken
    }
}

/// Reads what is in a pipe already, when the reactor may not have heard of it yet.
fn left_over(pipe: &Receiver) -> Vec<u8> {
    let mut part = Vec::new();
    // It does not wait, as the pipe belongs to the reactor. Then nothing is left.
    filling::read(pipe, &mut part, PART, None).ok();
    part
}

#[cfg(test)]
mod tests {
    use super::{Output, Room};

    // [PRG-60]
    #[test]
    fn small_reads_of_a_large_output_do_not_move_the_rest_each_time() {
        let all: Vec<u8> = (0..10_000).map(|value| value as u8).collect();
        let mut output = Output {
            pipe: None,
            room: Room::new(),
            bytes: all.clone(),
            start: 0,
        };
        let mut taken = Vec::new();
        loop {
            let part = output.take(7);
            if part.is_empty() {
                break;
            }
            taken.extend(part);
        }
        assert_eq!(taken, all);
        assert_eq!((output.bytes.len(), output.start), (0, 0));
        output.bytes = all.clone();
        let first = output.take(5000);
        assert_eq!(first, all[..5000]);
        assert_eq!((output.bytes.len(), output.start), (5000, 0));
    }
}
