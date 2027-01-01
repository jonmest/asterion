//! What the program says when every task waits and nothing can wake one (EFF-43).

use asterion_runtime_fibers::asleep;
use asterion_runtime_panics::trace;

use super::super::scopes::{Reason, State};
use super::super::{Clock, Id, World, registry, with};

/// A line for a task that waits.
struct Line {
    number: u64,
    text: String,
    /// The addresses that its calls come back to, the innermost first.
    calls: Vec<u64>,
}

/// Whether the message lists the calls of each task.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum With {
    /// Those that only some of the tasks have are under each task, and those that all have at the
    /// end.
    Calls,
    /// None, for `catch_panic` (MOD-30).
    Nothing,
}

/// The message of the panic when the tasks of the scheduler cannot go on.
pub(crate) fn stuck(scheduler: Id, with_calls: With) -> String {
    with(|world| message(world, scheduler, with_calls))
}

fn message(world: &World, scheduler: Id, with_calls: With) -> String {
    let Some(found) = world.schedulers.get(&scheduler) else {
        return String::new();
    };
    let (first, heading) = match found.clock {
        Clock::Simulated => (
            "the body of `async.simulated`",
            "`async.simulated` is stuck: every task waits, and nothing can wake one",
        ),
        Clock::Real => (
            "`main`",
            "the program is stuck: every task waits, and nothing can wake one",
        ),
    };
    let mut lines = Vec::new();
    visit(world, found.root, &mut lines);
    lines.sort_by_key(|line| line.number);
    let shared = if with_calls == With::Calls {
        shared_calls(&mut lines)
    } else {
        for line in &mut lines {
            line.calls.clear();
        }
        Vec::new()
    };
    let mut parts = vec![heading.to_owned()];
    for line in lines {
        let name = if line.number == 0 {
            first.to_owned()
        } else {
            format!("task {}", line.number)
        };
        let calls = trace::listed(&line.calls).replace('\n', "\n  ");
        parts.push(format!("  {name} waits {}{calls}", line.text));
    }
    parts.join("\n") + &trace::listed(&shared)
}

/// Takes the outermost calls that all of the tasks have from each of them, and gives them back.
fn shared_calls(lines: &mut [Line]) -> Vec<u64> {
    let mut shared = Vec::new();
    while let Some(outer) = lines.first().and_then(|line| line.calls.last().copied())
        && lines.iter().all(|line| line.calls.last() == Some(&outer))
    {
        for line in &mut *lines {
            line.calls.pop();
        }
        shared.push(outer);
    }
    shared.reverse();
    shared
}

/// Adds a line for the task `root`, or for the tasks of the scope that it waits for, and so on inward.
/// The body of a scope is the task that opened it.
fn visit(world: &World, root: Id, lines: &mut Vec<Line>) {
    let mut left = vec![(root, 0)];
    while let Some((task, number)) = left.pop() {
        let Some(found) = registry::task(task) else {
            continue;
        };
        let (state, child, fiber) = {
            let hot = found.hot();
            (hot.state, hot.child, hot.fiber)
        };
        let scope = if child != 0 {
            registry::scope(child)
        } else {
            None
        };
        if let Some(scope) = scope {
            for inner in scope.tasks().into_iter().rev() {
                let inner_number = if inner == scope.body {
                    number
                } else {
                    registry::task(inner).map_or(0, |found| found.number)
                };
                left.push((inner, inner_number));
            }
        } else if let State::Waiting(reason) = state {
            lines.push(Line {
                number,
                text: text(world, reason),
                // Nothing goes on with a task while every task waits.
                calls: asleep::waiting(fiber).map_or_else(Vec::new, |waiting| waiting.calls),
            });
        }
    }
}

/// What a task waits for.
pub(super) fn text(world: &World, reason: Reason) -> String {
    let channel = |id: Id| world.channels.get(&id).map_or(0, |found| found.number);
    match reason {
        Reason::Timer(_) => "for a timer".to_owned(),
        Reason::Task(task) => {
            let number = registry::task(task).map_or(0, |found| found.number);
            format!("for task {number}")
        }
        Reason::Scope => "for its scope".to_owned(),
        Reason::Lock(_) => "for a lock".to_owned(),
        Reason::Turn => "for the turn of a handler".to_owned(),
        Reason::Send(id) => format!("to send to channel {}, which is full", channel(id)),
        Reason::Receive(id) => format!("to receive from channel {}", channel(id)),
        Reason::Outside(work) => work.text().to_owned(),
    }
}
