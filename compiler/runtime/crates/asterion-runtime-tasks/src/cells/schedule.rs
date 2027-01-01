//! Handing ready tasks to their schedulers.

use std::sync::atomic::Ordering;

use crate::{Clock, World, scheduler, with};

use super::Woken;

/// Gives tasks that were woken to their schedulers, when the table is not locked.
pub(crate) fn schedule(woken: impl IntoIterator<Item = Woken>) {
    let mut first = None;
    let mut others = Vec::new();
    for task in woken {
        match task.cell.clock {
            Clock::Real => run_real(task),
            Clock::Simulated => {
                if first.is_none() {
                    first = Some(task);
                } else {
                    others.push(task);
                }
            }
        }
    }
    if let Some(first) = first {
        if others.is_empty() {
            with(|world| schedule_in(world, Some(first)));
        } else {
            with(|world| schedule_in(world, Some(first).into_iter().chain(others)));
        }
    }
}

/// Gives tasks that were woken to their schedulers, while the table is locked.
pub(crate) fn schedule_in(world: &mut World, woken: impl IntoIterator<Item = Woken>) {
    for task in woken {
        match task.cell.clock {
            Clock::Real => run_real(task),
            Clock::Simulated => {
                let cell = &task.cell;
                scheduler::line_up(world, cell.scheduler, cell.id, task.place);
            }
        }
    }
}

/// Hands a task of `main` that was queued to a thread.
fn run_real(task: Woken) {
    task.cell.counts().busy.fetch_add(1, Ordering::AcqRel);
    scheduler::hand_on(task.cell, task.place);
}
