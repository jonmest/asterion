//! What a reader has for the program and the program did not take yet.

use std::collections::VecDeque;
use std::mem;
use std::pin::pin;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use asterion_runtime_values::{text, values};
use tokio::sync::Notify;

use crate::messages::Received;
use crate::problems::Problem;

/// How many messages wait at most, and how many bytes they have, unless one alone has more. What comes
/// after them waits in `librdkafka`.
const MOST: usize = 10_000;
const MOST_BYTES: usize = 4 << 20;

/// How long the thread waits for room before it looks whether the reader was closed.
const LOOK: Duration = Duration::from_millis(100);

/// Something for the program, in the order of the variants of `Step`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    Message(Received),
    Reached,
}

/// How far a reader is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum End {
    Goes,
    /// Nothing comes any more.
    Over,
    Failed(Problem),
}

struct Waiting {
    steps: VecDeque<Step>,
    bytes: usize,
    end: End,
    is_closed: bool,
}

/// What the program can get now.
enum Next {
    Step(Step),
    End,
    Nothing,
}

/// What waits for the program.
pub(super) struct Steps {
    waiting: Mutex<Waiting>,
    /// Something came.
    came: Notify,
    /// There is room again.
    room: Condvar,
}

/// A step on its way to the program. If it does not get there, because its task was cancelled, it is
/// given again.
pub(crate) struct Taken {
    steps: Arc<Steps>,
    step: Option<Step>,
}

impl Taken {
    /// A new `Option[Step]` of the program, which has the step now.
    pub(crate) fn object(mut self) -> u64 {
        match self.step.take() {
            None => text::none(),
            Some(Step::Reached) => text::some_object(values::fields(1, &[], 0)),
            Some(Step::Message(received)) => {
                text::some_object(values::fields(0, &[received.object()], 0b1))
            }
        }
    }

    /// The message of the step, for a test, which has it now.
    #[cfg(test)]
    pub(crate) fn into_message(mut self) -> Option<Received> {
        match self.step.take()? {
            Step::Message(received) => Some(received),
            Step::Reached => None,
        }
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        if let Some(step) = self.step.take() {
            let mut waiting = self.steps.lock();
            waiting.bytes += step.size();
            waiting.steps.push_front(step);
            drop(waiting);
            self.steps.came.notify_waiters();
        }
    }
}

impl Step {
    fn size(&self) -> usize {
        match self {
            Step::Message(received) => received.size(),
            Step::Reached => 0,
        }
    }
}

impl Steps {
    pub(super) fn new() -> Steps {
        Steps {
            waiting: Mutex::new(Waiting {
                steps: VecDeque::new(),
                bytes: 0,
                end: End::Goes,
                is_closed: false,
            }),
            came: Notify::new(),
            room: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds a step, after there is room for it.
    pub(super) fn add(&self, step: Step) {
        let mut waiting = self.lock();
        while !waiting.is_closed && (waiting.steps.len() >= MOST || waiting.bytes >= MOST_BYTES) {
            let waited = self.room.wait_timeout(waiting, LOOK);
            waiting = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
        waiting.bytes += step.size();
        waiting.steps.push_back(step);
        drop(waiting);
        self.came.notify_waiters();
    }

    /// No step comes after those that are there.
    pub(super) fn finish(&self) {
        self.set_end(End::Over);
    }

    /// The program gets this failure after the steps that are there.
    pub(super) fn fail(&self, problem: Problem) {
        self.set_end(End::Failed(problem));
    }

    fn set_end(&self, end: End) {
        let mut waiting = self.lock();
        if waiting.end == End::Goes {
            waiting.end = end;
        }
        drop(waiting);
        self.came.notify_waiters();
    }

    /// Whether the thread has something to do.
    pub(super) fn are_open(&self) -> bool {
        let waiting = self.lock();
        !waiting.is_closed && waiting.end == End::Goes
    }

    pub(super) fn close(&self) {
        let mut waiting = self.lock();
        waiting.is_closed = true;
        drop(mem::take(&mut waiting.steps));
        drop(waiting);
        self.room.notify_all();
        self.came.notify_waiters();
    }

    /// Waits for the next step. It is empty at the end.
    pub(super) async fn next(self: &Arc<Steps>) -> Result<Taken, Problem> {
        loop {
            let mut came = pin!(self.came.notified());
            came.as_mut().enable();
            let step = match self.take()? {
                Next::Step(step) => Some(step),
                Next::End => None,
                Next::Nothing => {
                    came.await;
                    continue;
                }
            };
            return Ok(Taken {
                steps: Arc::clone(self),
                step,
            });
        }
    }

    /// The next step, the end, or that there is nothing yet.
    fn take(&self) -> Result<Next, Problem> {
        let mut waiting = self.lock();
        if let Some(step) = waiting.steps.pop_front() {
            let was_full = waiting.steps.len() + 1 >= MOST || waiting.bytes >= MOST_BYTES;
            waiting.bytes = waiting.bytes.saturating_sub(step.size());
            drop(waiting);
            if was_full {
                self.room.notify_all();
            }
            return Ok(Next::Step(step));
        }
        match &waiting.end {
            End::Failed(problem) => Err(problem.clone()),
            End::Over => Ok(Next::End),
            End::Goes if waiting.is_closed => Ok(Next::End),
            End::Goes => Ok(Next::Nothing),
        }
    }
}
