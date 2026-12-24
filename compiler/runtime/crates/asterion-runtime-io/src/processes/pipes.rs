//! The input and the outputs of a program that runs.

use std::fs::File;
use std::io::{PipeReader, Read};
use std::os::fd::{AsFd, OwnedFd};
use std::process::Child as Started;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::unix::pipe::{Receiver, Sender};
use tokio::sync::{Mutex as Lock, OwnedMutexGuard};

use super::child::Child;
use super::problems::Problem;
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
        // Nobody else has the pipe yet.
        let Ok(mut pipe) = Arc::clone(&self.pipe).try_lock_owned() else {
            return;
        };
        let child = Arc::clone(child);
        drop(reactor::tokio().spawn(async move {
            // A program need not read its input.
            write_all(&mut pipe, &bytes, &child).await.ok();
        }));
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
        drop(reactor::tokio().spawn(async move {
            *pipe.lock().await = None;
        }));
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
    /// Bytes that came and were not given to the program yet.
    bytes: Vec<u8>,
}

impl Output {
    fn of(pipe: Option<OwnedFd>) -> Output {
        Output {
            pipe: pipe.and_then(|pipe| Receiver::from_owned_fd(pipe).ok()),
            bytes: Vec::new(),
        }
    }

    /// Waits for more bytes, and says whether some came. The output ends when everyone who could
    /// write to it has closed it, or when nothing of the program is left: a process that went away
    /// to a session of its own may keep it open for ever.
    async fn more(&mut self, child: &Child) -> bool {
        let Some(pipe) = self.pipe.as_mut() else {
            return false;
        };
        let mut part = vec![0; PART];
        let came = match race::unless(pipe.read(&mut part), child.gone()).await {
            Some(came) => came.unwrap_or(0),
            None => left_over(pipe, &mut part),
        };
        if came == 0 {
            self.pipe = None;
            return false;
        }
        self.bytes.extend(part.get(..came).unwrap_or_default());
        true
    }

    /// The next bytes, at most `count`, and none at the end.
    pub(super) async fn read(&mut self, count: usize, child: &Child) -> Vec<u8> {
        if count > 0 && self.bytes.is_empty() {
            self.more(child).await;
        }
        self.take(count)
    }

    /// Everything until the end, or `None` as soon as it is more than `most` bytes.
    pub(super) async fn all(&mut self, most: u64, child: &Child) -> Option<Vec<u8>> {
        loop {
            if u64::try_from(self.bytes.len()).unwrap_or(u64::MAX) > most {
                return None;
            }
            if !self.more(child).await {
                return Some(self.take(usize::MAX));
            }
        }
    }

    /// Waits for more bytes unless more than `most` are kept already, and says whether some came.
    pub(super) async fn keep(&mut self, most: u64, child: &Child) -> Result<bool, TooMuch> {
        if u64::try_from(self.bytes.len()).unwrap_or(u64::MAX) > most {
            return Err(TooMuch);
        }
        Ok(self.more(child).await)
    }

    fn take(&mut self, count: usize) -> Vec<u8> {
        let count = count.min(self.bytes.len());
        self.bytes.drain(..count).collect()
    }
}

/// Reads what is in a pipe already, when the reactor may not have heard of it yet.
fn left_over(pipe: &Receiver, part: &mut [u8]) -> usize {
    let Ok(own) = pipe.as_fd().try_clone_to_owned() else {
        return 0;
    };
    File::from(own).read(part).unwrap_or(0)
}
