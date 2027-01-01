//! Handing ready tasks to their schedulers.

use std::sync::atomic::Ordering;

use crate::{Clock, World, scheduler, with};

use super::Woken;

/// Gives tasks that were woken to their schedulers, when the table is not locked.
pub(crate) fn schedule(woken: impl IntoIterator<Item = Woken>) {
    for task in woken {
        match task.cell.clock {
            Clock::Real => run_real(task),
            Clock::Simulated => {
                let place = task.place;
                let scheduler = task.cell.scheduler;
                match scheduler::line_up_here(scheduler, task.cell, place) {
                    Ok(()) => {}
                    Err(cell) => with(|world| scheduler::line_up(world, scheduler, cell, place)),
                }
            }
        }
    }
}

/// Gives tasks that were woken to their schedulers, while the table is locked.
pub(crate) fn schedule_in(world: &mut World, woken: impl IntoIterator<Item = Woken>) {
    for task in woken {
        match task.cell.clock {
            Clock::Real => run_real(task),
            Clock::Simulated => {
                let place = task.place;
                let scheduler = task.cell.scheduler;
                scheduler::line_up(world, scheduler, task.cell, place);
            }
        }
    }
}

/// Hands a task of `main` that was queued to a thread.
fn run_real(task: Woken) {
    task.cell.counts().busy.fetch_add(1, Ordering::AcqRel);
    scheduler::hand_on(task.cell, task.place);
}
