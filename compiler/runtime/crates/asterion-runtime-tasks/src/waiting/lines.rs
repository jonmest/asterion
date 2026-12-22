//! What the program says when every task waits and nothing can wake one (EFF-43).

use super::super::scopes::{Reason, State};
use super::super::{Clock, Id, World, registry, with};

/// A line for a task that waits.
struct Line {
    number: u64,
    text: String,
}

/// The message of the panic when the tasks of the scheduler cannot go on.
pub(crate) fn stuck(scheduler: Id) -> String {
    with(|world| message(world, scheduler))
}

fn message(world: &World, scheduler: Id) -> String {
    let Some(found) = world.schedulers.get(&scheduler) else {
        return String::new();
    };
    let (first, heading) = match found.clock {
        Clock::Simulated => (
            "the body of `async.simulate`",
            "`async.simulate` cannot go on: every task waits, and nothing can wake one",
        ),
        Clock::Real => (
            "`main`",
            "the program cannot go on: every task waits, and nothing can wake one",
        ),
    };
    let mut lines = Vec::new();
    visit(world, found.root, 0, &mut lines);
    lines.sort_by_key(|line| line.number);
    let mut parts = vec![heading.to_owned()];
    for line in lines {
        let name = if line.number == 0 {
            first.to_owned()
        } else {
            format!("task {}", line.number)
        };
        parts.push(format!("  {name} waits {}", line.text));
    }
    parts.join("\n")
}

/// Adds a line for the task, or for the tasks of the scope that it waits for. The body of a scope
/// is the task that opened it.
fn visit(world: &World, task: Id, number: u64, lines: &mut Vec<Line>) {
    let Some(found) = registry::task(task) else {
        return;
    };
    let (state, child) = {
        let hot = found.hot();
        (hot.state, hot.child)
    };
    if let Some(scope) = child.and_then(registry::scope) {
        for inner in scope.tasks() {
            let inner_number = if inner == scope.body {
                number
            } else {
                registry::task(inner).map_or(0, |found| found.number)
            };
            visit(world, inner, inner_number, lines);
        }
        return;
    }
    if let State::Waiting(reason) = state {
        lines.push(Line {
            number,
            text: text(world, reason),
        });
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
