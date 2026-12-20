//! The timers of a scheduler: when each is due, in the order in which they were set, and the clock
//! of a simulation, which goes on to the next timer when every task waits.

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_panics::failure;

use super::super::scopes;
use super::super::{After, Clock, Id, World, answer, with};
use super::run::Place;

/// When a timer is due, and the order of timers that are due at the same moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TimerKey {
    pub(super) due: i64,
    pub(super) set: u64,
}

/// What a timer does when it is due.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Timer {
    /// Wakes a task that sleeps.
    Wake(Id),
    /// Ends the time of `async.timeout` for a scope.
    Timeout(Id),
}

/// Sets a timer that is due after `millis` milliseconds.
pub(crate) fn set_timer(world: &mut World, scheduler: Id, millis: i64, timer: Timer) -> TimerKey {
    let id = scheduler;
    let now = now(world, scheduler);
    let Some(scheduler) = world.schedulers.get_mut(&scheduler) else {
        failure::panic("a timer of a scheduler that has ended")
    };
    let key = TimerKey {
        due: now.saturating_add(millis.max(0)),
        set: scheduler.set,
    };
    scheduler.set += 1;
    scheduler.timers.insert(key, timer);
    if scheduler.clock == Clock::Real {
        let millis = u64::try_from(millis).unwrap_or(0);
        world.after.push(After::Timer {
            scheduler: id,
            key,
            millis,
        });
    }
    key
}

/// Takes a timer away before it is due.
pub(crate) fn remove_timer(world: &mut World, scheduler: Id, key: TimerKey) {
    if let Some(scheduler) = world.schedulers.get_mut(&scheduler) {
        scheduler.timers.remove(&key);
    }
}

/// The time of a scheduler, in milliseconds since it started.
pub(super) fn now(world: &World, scheduler: Id) -> i64 {
    let Some(scheduler) = world.schedulers.get(&scheduler) else {
        return 0;
    };
    match scheduler.clock {
        Clock::Simulated => scheduler.now,
        Clock::Real => i64::try_from(scheduler.started.elapsed().as_millis()).unwrap_or(i64::MAX),
    }
}

/// Lets the clock of a simulation go on to the next timer, and fires the timers that are due then.
/// Gives back whether there was one.
pub(super) fn advance(scheduler: Id) -> bool {
    with(|world| {
        let found = world.schedulers.get(&scheduler)?;
        let key = found.timers.keys().next().copied()?;
        fire(world, scheduler, key.due);
        Some(())
    })
    .is_some()
}

/// Fires the timers that are due at `due` or before, in the order in which they were set.
pub(super) fn fire(world: &mut World, scheduler: Id, due: i64) {
    if let Some(found) = world.schedulers.get_mut(&scheduler)
        && found.clock == Clock::Simulated
    {
        found.now = due;
    }
    loop {
        let Some(found) = world.schedulers.get_mut(&scheduler) else {
            return;
        };
        let Some(entry) = found.timers.first_entry() else {
            return;
        };
        if entry.key().due > due {
            return;
        }
        match entry.remove() {
            Timer::Wake(task) => {
                scopes::wake(world, task, answer(0), Results::Numbers, Place::Back);
            }
            Timer::Timeout(scope) => scopes::time_up(world, scope),
        }
    }
}
