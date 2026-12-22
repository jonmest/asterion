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
    if found.is_empty()
        && let Some(stopped) = threads::thread_of(0)
    {
        // `main` or a test, outside of every scope.
        let threads::Stopped {
            thread,
            base,
            after,
        } = stopped;
        return format!("0\t{thread}\t{base}\t{after}\truns\n");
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
            // A task that runs may be in the runtime library, where a debugger does not find its calls.
            let call = thread.map_or(call, |stopped| Some((stopped.base, stopped.after)));
            let (base, after) = call.unwrap_or((0, 0));
            let thread = thread.map_or(0, |stopped| stopped.thread);
            // Writing to a `String` cannot fail.
            writeln!(text, "{number}\t{thread}\t{base}\t{after}\t{does}").ok();
        }
    });
    text
}
