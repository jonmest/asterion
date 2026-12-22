//! What every task of `main` does now, for a debugger (PRG-76). It has stopped every thread, so
//! nothing here asks one of them. It runs this on the thread that it looks at.

use std::fmt::Write;

use asterion_runtime_fibers::{asleep, threads};

use super::super::scopes::State;
use super::super::with;
use super::lines;
use super::seen;
use crate::Clock;

/// A line for each task that has not ended, with these parts and a tab between them: its number, the
/// thread that runs it, the frame pointer of the call that it waits in, the address that this call
/// comes back to, and what it does. A part that a task does not have is 0.
#[must_use]
pub fn tasks_for_debugger() -> String {
    let mut found = Vec::new();
    for task in seen::tasks(Clock::Real) {
        let hot = task.hot();
        if hot.child.is_some() || matches!(hot.state, State::Done) {
            continue;
        }
        found.push((
            task.number,
            threads::thread_of(task.id),
            asleep::innermost_call(hot.fiber),
            hot.state,
        ));
    }
    found.sort_by_key(|(number, ..)| *number);
    let mut text = String::new();
    with(|world| {
        for (number, thread, call, state) in found {
            let does = match (state, thread) {
                (_, Some(_)) | (State::Running | State::Done, None) => "runs".to_owned(),
                (State::Ready, None) => "is ready".to_owned(),
                (State::Waiting(reason), None) => {
                    format!("waits {}", lines::text(world, reason))
                }
            };
            let (thread, (base, after)) = (thread.unwrap_or(0), call.unwrap_or((0, 0)));
            // Writing to a `String` cannot fail.
            writeln!(text, "{number}\t{thread}\t{base}\t{after}\t{does}").ok();
        }
    });
    text
}
