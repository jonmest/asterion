//! What every task does now, for a person who looks into a running program (PRG-55), and for the
//! message about a test that does not end (MOD-22).

use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_fibers::asleep;
use asterion_runtime_fibers::threads;

use super::super::cells::Cell;
use super::super::scopes::State;
use super::super::{Clock, Id, registry, with};
use super::lines;

/// A task and what it does. A task that waits for the tasks of its scope is not one of them: its
/// calls are at the end of those of each task in the scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// Its number, as in the message when every task waits (EFF-43), or 0 for `main` or the body of
    /// `async.simulated`.
    pub number: u64,
    /// What it does.
    pub does: Does,
    /// The addresses in the code of the program that its calls come back to, the innermost first.
    /// None are known of a task that has not started, or that ran and did not answer.
    pub calls: Vec<u64>,
}

/// What a task does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
    /// It runs on a thread.
    Runs,
    /// It can go on, and waits until a thread takes it.
    Ready,
    /// It waits for this, as in "for a lock", for this time.
    Waits(String, Duration),
}

/// Every task of `main` that has not ended, in the order of their numbers.
#[must_use]
pub fn all() -> Vec<Seen> {
    all_of(Clock::Real)
}

/// The same for a test: every task under `async.simulated`.
#[must_use]
pub fn all_in_test() -> Vec<Seen> {
    all_of(Clock::Simulated)
}

fn all_of(clock: Clock) -> Vec<Seen> {
    let running = threads::now();
    let mut all = Vec::new();
    let mut waiting = Vec::new();
    for task in tasks(clock) {
        // While the task is locked, no thread goes on with it, so its calls stay as they are.
        let hot = task.hot();
        let state = hot.state;
        if hot.child.is_some() || matches!(state, State::Done) {
            continue;
        }
        let asleep = asleep::waiting(hot.fiber);
        drop(hot);
        let number = task.number;
        match (state, asleep) {
            (State::Done, _) => {}
            (State::Waiting(reason), Some(asleep)) => {
                waiting.push((number, reason, asleep));
            }
            // It is about to wait, or just goes on.
            (State::Running | State::Waiting(_), _) => {
                let doing = running.iter().find(|doing| doing.task == task.id);
                all.push(Seen {
                    number,
                    does: Does::Runs,
                    calls: doing.map_or_else(Vec::new, |doing| doing.calls.clone()),
                });
            }
            (State::Ready, asleep) => all.push(Seen {
                number,
                does: Does::Ready,
                calls: asleep.map_or_else(Vec::new, |asleep| asleep.calls),
            }),
        }
    }
    // The table says which channel is which. It is locked only for that.
    with(|world| {
        for (number, reason, asleep) in waiting {
            all.push(Seen {
                number,
                does: Does::Waits(lines::text(world, reason), asleep.time),
                calls: asleep.calls,
            });
        }
    });
    if all.is_empty() {
        // `main` or the test has not opened a scope, or has done so and goes on after it.
        all.extend(running.into_iter().map(|doing| Seen {
            number: 0,
            does: Does::Runs,
            calls: doing.calls,
        }));
    }
    all.sort_by_key(|seen| seen.number);
    all
}

/// How many tasks of `main` have not ended, without those that wait for the tasks of their scope.
#[must_use]
pub fn count() -> usize {
    let is_one = |task: &Cell| {
        let hot = task.hot();
        hot.child.is_none() && !matches!(hot.state, State::Done)
    };
    tasks(Clock::Real).filter(|task| is_one(task)).count()
}

/// The tasks with this clock, in the order of their numbers.
pub(super) fn tasks(clock: Clock) -> impl Iterator<Item = Arc<Cell>> {
    let all: Vec<(Id, _)> = registry::all_tasks(clock);
    all.into_iter().map(|(_, task)| task)
}
