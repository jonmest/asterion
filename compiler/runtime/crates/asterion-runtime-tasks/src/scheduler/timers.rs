//! The timers of a scheduler: when each is due, in the order in which they were set, and the clock
//! of a simulation, which goes on to the next timer when every task waits. For a scheduler of
//! `main`, a timer of Tokio waits for the first of them.

use std::time::Instant;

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

impl TimerKey {
    /// When it is due, on the clock of its scheduler.
    pub(crate) fn due(self) -> i64 {
        self.due
    }
}

/// What a timer does when it is due.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Timer {
    /// Wakes a task that sleeps.
    Wake(Id),
    /// Ends the time of `async.timeout` for a scope.
    Timeout(Id),
}

/// Sets a timer that is due after `micros` microseconds.
pub(crate) fn set_timer(world: &mut World, scheduler: Id, micros: i64, timer: Timer) -> TimerKey {
    let due = time(world, scheduler).saturating_add(micros.max(0));
    set_timer_due(world, scheduler, due, timer)
}

/// Sets a timer that is due when the clock of the scheduler shows `due`.
pub(crate) fn set_timer_due(world: &mut World, scheduler: Id, due: i64, timer: Timer) -> TimerKey {
    let id = scheduler;
    let now = time(world, scheduler);
    let Some(scheduler) = world.schedulers.get_mut(&scheduler) else {
        failure::panic("a timer of a scheduler that has ended")
    };
    let key = TimerKey {
        due,
        set: scheduler.set,
    };
    scheduler.set += 1;
    scheduler.timers.insert(key, timer);
    // Tokio waits for the first timer only: one that is due later is fired after it, by `rearm`.
    let first = scheduler.armed.is_none_or(|armed| key.due < armed.due);
    if scheduler.clock == Clock::Real && first {
        scheduler.armed = Some(key);
        let micros = u64::try_from(due.saturating_sub(now)).unwrap_or(0);
        world.after.push(After::Timer {
            scheduler: id,
            key,
            micros,
        });
    }
    key
}

/// The timer of Tokio that waited for `key` ended, after the timers that were due fired. If Tokio
/// waited for the first timer of the scheduler with it, it waits for the timer that is first now.
/// A timer that was taken away keeps what Tokio waits for until then, so that most timers of
/// `async.timeout`, which end before they are due, never reach Tokio.
pub(super) fn rearm(world: &mut World, scheduler: Id, ended: TimerKey) {
    let now = time(world, scheduler);
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        return;
    };
    if found.armed != Some(ended) {
        return;
    }
    found.armed = found.timers.keys().next().copied();
    if let Some(key) = found.armed {
        let micros = u64::try_from(key.due.saturating_sub(now)).unwrap_or(0);
        world.after.push(After::Timer {
            scheduler,
            key,
            micros,
        });
    }
}

/// Takes a timer away before it is due.
pub(crate) fn remove_timer(world: &mut World, scheduler: Id, key: TimerKey) {
    if let Some(scheduler) = world.schedulers.get_mut(&scheduler) {
        scheduler.timers.remove(&key);
    }
}

/// The time of a scheduler, in microseconds since it started.
pub(crate) fn time(world: &World, scheduler: Id) -> i64 {
    let Some(scheduler) = world.schedulers.get(&scheduler) else {
        return 0;
    };
    match scheduler.clock {
        Clock::Simulated => scheduler.now,
        Clock::Real => real_now(scheduler.counts.started),
    }
}

/// The time of a real clock that started at `started`, in microseconds.
pub(crate) fn real_now(started: Instant) -> i64 {
    i64::try_from(started.elapsed().as_micros()).unwrap_or(i64::MAX)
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
