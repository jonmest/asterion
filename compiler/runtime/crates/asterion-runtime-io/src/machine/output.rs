//! The standard output of tasks (PRG-11). Whoever reads it can be slow or stop, and a write waits for that. The threads
//! that run tasks are few, so some tasks that print would hold up all others, and timers and connections as well. So
//! text without room goes to a thread for work that blocks, one after the other, and only its task waits.

use std::sync::{Mutex, MutexGuard, PoisonError};

use asterion_runtime_panics::console::{self, Lost};
use asterion_runtime_tasks as tasks;
use tokio::sync::Mutex as Lock;

use crate::reactor::{self, Waited, Work};

/// Whether a thread waits for the reader. Text that need not wait is written under this lock, which is held as shortly
/// as the one that the output has itself.
static WAITS: Mutex<bool> = Mutex::new(false);

/// Texts that have no room wait here in the order in which they came.
static LINE: Lock<()> = Lock::const_new(());

fn waits() -> MutexGuard<'static, bool> {
    WAITS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes to the standard output.
///
/// # Errors
///
/// If the text, or some that waited, could not be written.
pub fn print(text: &[u8]) -> Result<(), Lost> {
    if !tasks::in_task() {
        return console::print(text);
    }
    if let Some(written) = now(text) {
        return written;
    }
    let text = text.to_vec();
    match tasks::without_stop(|| reactor::wait(Work::Output, in_line(text))) {
        Waited::Done(written) => written,
        // Nothing stops it here.
        Waited::Stopped(_) => Ok(()),
    }
}

/// Writes a text if there is room for it.
fn now(text: &[u8]) -> Option<Result<(), Lost>> {
    let waits = waits();
    if *waits {
        return None;
    }
    console::print_now(text)
}

/// Writes a text when those before it are written.
async fn in_line(text: Vec<u8>) -> Result<(), Lost> {
    let _first = LINE.lock().await;
    {
        let mut waits = waits();
        if let Some(written) = console::print_now(&text) {
            return written;
        }
        *waits = true;
    }
    let written = reactor::tokio().spawn_blocking(move || {
        let written = console::print(&text);
        *waits() = false;
        written
    });
    written.await.unwrap_or(Err(Lost::Failed))
}
