//! The standard output and the standard error of tasks (PRG-11, PRG-172). Whoever reads them can be slow or stop, and a
//! write waits for that. The threads that run tasks are few, so some tasks that write would hold up all others, and
//! timers and connections as well. So text without room goes to a thread for work that blocks, one after the other, and
//! only its task waits.

use std::sync::{Mutex, MutexGuard, PoisonError};

use asterion_runtime_panics::console::{self, Lost};
use asterion_runtime_panics::failure;
use asterion_runtime_tasks as tasks;
use tokio::sync::Mutex as Lock;

use crate::reactor::{self, Waited, Work};

/// What writes a text, and says what became of it.
type Writes<T> = fn(&[u8]) -> T;

/// One of the two.
struct Output<T: 'static> {
    /// Whether a thread waits for the reader. Text that need not wait is written under this lock, which is held as
    /// shortly as the one that the output has itself.
    waits: Mutex<bool>,
    /// Texts that have no room wait here in the order in which they came.
    line: Lock<()>,
    /// Writes a text if that does not wait.
    now: Writes<Option<T>>,
    /// Writes a text, and waits for that.
    whole: Writes<T>,
}

static OUTPUT: Output<Result<(), Lost>> = Output {
    waits: Mutex::new(false),
    line: Lock::const_new(()),
    now: console::print_now,
    whole: console::print,
};

static ERRORS: Output<()> = Output {
    waits: Mutex::new(false),
    line: Lock::const_new(()),
    now: console::print_error_now,
    whole: console::print_error,
};

/// Writes to the standard output.
///
/// # Errors
///
/// If the text, or some that waited, could not be written.
pub fn print(text: &[u8]) -> Result<(), Lost> {
    OUTPUT.write(text)
}

/// Writes to the standard error, or not, as [`console::print_error`].
pub fn print_error(text: &[u8]) {
    ERRORS.write(text);
}

/// Writes a line to the standard error, or not, as [`console::print_error`]. Short lines need no
/// memory of their own.
pub fn print_error_line(text: &[u8]) {
    /// How long a line may be to keep its text and line break on the stack.
    const STACK: usize = 512;
    let length = text.len().saturating_add(1);
    if length <= STACK {
        let mut line = [0_u8; STACK];
        if let Some(place) = line.get_mut(..text.len()) {
            place.copy_from_slice(text);
            if let Some(last) = line.get_mut(text.len()) {
                *last = b'\n';
                if let Some(whole) = line.get(..length) {
                    print_error(whole);
                    return;
                }
            }
        }
    }
    let mut line = Vec::with_capacity(length);
    line.extend_from_slice(text);
    line.push(b'\n');
    print_error(&line);
}

impl<T: Send + 'static> Output<T> {
    fn waits(&self) -> MutexGuard<'_, bool> {
        self.waits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&'static self, text: &[u8]) -> T {
        if !tasks::in_task() {
            return (self.whole)(text);
        }
        if let Some(written) = self.now(text) {
            return written;
        }
        let text = text.to_vec();
        match tasks::without_stop(|| reactor::wait(Work::Output, self.in_line(text))) {
            Waited::Done(Some(written)) => written,
            Waited::Done(None) | Waited::Stopped(_) => {
                failure::panic("the thread that writes for a task stopped")
            }
        }
    }

    fn now(&self, text: &[u8]) -> Option<T> {
        let waits = self.waits();
        if *waits {
            return None;
        }
        (self.now)(text)
    }

    /// Writes a text when those before it are written.
    async fn in_line(&'static self, text: Vec<u8>) -> Option<T> {
        let _first = self.line.lock().await;
        {
            let mut waits = self.waits();
            if let Some(written) = (self.now)(&text) {
                return Some(written);
            }
            *waits = true;
        }
        let written = reactor::tokio().spawn_blocking(move || {
            let written = (self.whole)(&text);
            *self.waits() = false;
            written
        });
        written.await.ok()
    }
}
