//! Writes lines to the standard error on a thread of its own. Writing waits for whoever reads it, such as
//! a program that collects logs and hangs, and neither the messages nor the end of a program may wait
//! for that.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, Once, PoisonError};
use std::thread;
use std::time::Duration;

use asterion_runtime_panics::notes::{self, Level};

/// How many lines wait at most. The oldest ones go for new ones.
const MOST: usize = 1000;

/// The lines that wait, and the thread that writes them.
struct Writer {
    lines: Mutex<Lines>,
    /// Lines came, or all of them were written.
    changed: Condvar,
    thread: Once,
}

struct Lines {
    waiting: VecDeque<(Level, String)>,
    is_writing: bool,
}

static WRITER: Writer = Writer {
    lines: Mutex::new(Lines {
        waiting: VecDeque::new(),
        is_writing: false,
    }),
    changed: Condvar::new(),
    thread: Once::new(),
};

impl Writer {
    fn lock(&self) -> MutexGuard<'_, Lines> {
        self.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes the lines, for as long as the program runs.
    fn run(&self) {
        let mut lines = self.lock();
        loop {
            lines.is_writing = false;
            self.changed.notify_all();
            let has_none = |lines: &mut Lines| lines.waiting.is_empty();
            let waited = self.changed.wait_while(lines, has_none);
            lines = waited.unwrap_or_else(PoisonError::into_inner);
            let Some(line) = lines.waiting.pop_front() else {
                continue;
            };
            lines.is_writing = true;
            drop(lines);
            notes::say(line.0, &line.1);
            lines = self.lock();
        }
    }
}

/// Has a line written soon.
pub(crate) fn line(level: Level, line: String) {
    let mut lines = WRITER.lock();
    if lines.waiting.len() == MOST {
        lines.waiting.pop_front();
    }
    lines.waiting.push_back((level, line));
    drop(lines);
    WRITER.thread.call_once(|| {
        let thread = thread::Builder::new().name("kafka-notices".to_owned());
        // Without a thread, the lines are not written, and the program goes on.
        drop(thread.spawn(|| WRITER.run()));
    });
    WRITER.changed.notify_all();
}

/// Waits until every line is written, but not longer than `limit`. For the end of a program.
pub(crate) fn finish(limit: Duration) {
    let lines = WRITER.lock();
    let has_some = |lines: &mut Lines| lines.is_writing || !lines.waiting.is_empty();
    drop(WRITER.changed.wait_timeout_while(lines, limit, has_some));
}
