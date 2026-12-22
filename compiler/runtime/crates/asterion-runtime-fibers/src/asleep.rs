//! Where a fiber that waits stopped and since when, for a list of what every task does (PRG-55).
//!
//! The thread that runs the fiber notes it just before it puts the fiber aside, and takes it back
//! once the fiber goes on. The code that lists the tasks reads it on another thread, while it makes
//! sure that the fiber does not go on.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use asterion_runtime_objects::memory;

use crate::fibers::Fiber;
use crate::frames::{self, Frame};
use crate::threads;

/// Where a fiber stopped. All of it is 0 while the fiber runs.
#[derive(Debug, Default)]
pub(crate) struct Asleep {
    /// The two words of the call that waits.
    frame: (AtomicU64, AtomicU64),
    /// The fiber that the code of this one runs, and that waits: that of a `handle` in a task, or
    /// that of a task of a simulation. 0 if the code waits itself.
    inner: AtomicU64,
    /// The moment, as `moment` gives it.
    since: AtomicU64,
}

impl Asleep {
    /// Notes that the code of the fiber waits in the call `frame`, or that `inner` does.
    pub(crate) fn begin(&self, frame: Frame, inner: u64) {
        let (base, after) = frame.words();
        self.since.store(moment(), Ordering::Relaxed);
        self.inner.store(inner, Ordering::Relaxed);
        self.frame.1.store(after, Ordering::Relaxed);
        self.frame.0.store(base, Ordering::Release);
    }

    /// The call that waits, unless the fiber runs.
    fn frame(&self) -> Option<Frame> {
        let base = self.frame.0.load(Ordering::Acquire);
        (base != 0).then(|| Frame::of(base, self.frame.1.load(Ordering::Relaxed)))
    }

    /// Notes that the fiber goes on.
    pub(crate) fn end(&self) {
        self.frame.0.store(0, Ordering::Release);
    }
}

/// The time since the system started in milliseconds, from the clock that costs the least. It is a
/// few milliseconds behind.
fn moment() -> u64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is valid for writing.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC_COARSE, &raw mut now) };
    let millis = now.tv_sec.saturating_mul(1000) + now.tv_nsec / 1_000_000;
    millis.cast_unsigned()
}

/// What is known of a fiber that waits.
#[derive(Debug)]
pub struct Waiting {
    /// How long it has waited.
    pub time: Duration,
    /// The addresses in the code of the program that its calls come back to, the innermost first,
    /// and then those of the code that waits for its task.
    pub calls: Vec<u64>,
}

/// Where `fiber` waits, or `None` if it does not wait.
///
/// The fiber is alive and does not go on before this comes back: the caller holds the lock that a
/// scheduler takes before it goes on with the task.
#[must_use]
pub fn waiting(fiber: u64) -> Option<Waiting> {
    let asleep = &of(fiber)?.asleep;
    asleep.frame()?;
    let mut calls = Vec::new();
    add_calls(fiber, Part::Rest, &mut calls);
    let since = asleep.since.load(Ordering::Relaxed);
    Some(Waiting {
        time: Duration::from_millis(moment().saturating_sub(since)),
        calls,
    })
}

/// The two words of the call in which `fiber` waits, or the fiber of a `handle` that its code runs,
/// for a debugger. The fiber is alive and does not go on meanwhile, as for `waiting`.
#[must_use]
pub fn innermost_call(fiber: u64) -> Option<(u64, u64)> {
    let asleep = &of(fiber)?.asleep;
    let frame = asleep.frame()?;
    let inner = innermost_call(asleep.inner.load(Ordering::Relaxed));
    Some(inner.unwrap_or(frame.words()))
}

/// Which calls of a fiber are wanted.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Those on its own stack. The first of them comes back to the code that went on with the fiber
    /// the last time, which has itself gone on since.
    Own,
    /// Those too that wait until its task ends.
    Rest,
}

/// Adds the calls of a fiber that waits, after those of the fiber that its code runs.
fn add_calls(fiber: u64, part: Part, calls: &mut Vec<u64>) {
    let Some(found) = of(fiber) else {
        return;
    };
    let Some(frame) = found.asleep.frame() else {
        return;
    };
    add_calls(found.asleep.inner.load(Ordering::Relaxed), Part::Own, calls);
    let stack = found.stack();
    let wanted = |frame: &Frame| part == Part::Rest || frame.is_on(&stack);
    calls.extend(threads::calls_of_program(
        frames::walk(frame).take_while(wanted),
    ));
}

fn of<'fiber>(fiber: u64) -> Option<&'fiber Fiber> {
    // SAFETY: the number is 0 or that of a fiber that is alive, as the callers make sure. What is
    // read of it was written before it waited, or changes only with atomic operations.
    unsafe { memory::pointer::<Fiber>(fiber).as_ref() }
}
