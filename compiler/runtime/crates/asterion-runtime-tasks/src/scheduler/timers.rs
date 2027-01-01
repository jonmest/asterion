//! The timers of a scheduler: when each is due, in the order in which they were set, and the clock
//! of a simulation, which goes on to the next timer when every task waits. For a scheduler of
//! `main`, a timer of Tokio waits for the first of them.

use std::time::Instant;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_panics::failure;
use tokio::sync::watch;

use super::super::scopes;
use super::super::{After, Clock, Id, World, answer, with};
use super::run::{Place, Scheduler};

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
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        failure::panic("a timer of a scheduler that has ended")
    };
    let now = now_of(found);
    let due = now.saturating_add(micros.max(0));
    let (key, armed) = set_in(found, scheduler, due, now, timer);
    world.after.extend(armed);
    key
}

/// Sets a timer that is due when the clock of the scheduler shows `due`.
pub(crate) fn set_timer_due(world: &mut World, scheduler: Id, due: i64, timer: Timer) -> TimerKey {
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        failure::panic("a timer of a scheduler that has ended")
    };
    let now = now_of(found);
    let (key, armed) = set_in(found, scheduler, due, now, timer);
    world.after.extend(armed);
    key
}

/// Adds the timer to its scheduler, and gives back what Tokio has to wait for.
fn set_in(
    found: &mut Scheduler,
    scheduler: Id,
    due: i64,
    now: i64,
    timer: Timer,
) -> (TimerKey, Option<After>) {
    let key = TimerKey {
        due,
        set: found.set,
    };
    found.set += 1;
    found.timers.insert(key, timer);
    let armed = if found.clock == Clock::Real {
        arm(found, scheduler, key, now)
    } else {
        None
    };
    (key, armed)
}

/// What lets Tokio wait for `key`, unless it waits for one that is due before it or with it: `rearm`
/// does the same again for the timer that is first then. So Tokio waits for few timers at a time,
/// however many short ones come and go while a long one is set.
fn arm(scheduler: &mut Scheduler, id: Id, key: TimerKey, now: i64) -> Option<After> {
    if scheduler
        .armed
        .last()
        .is_some_and(|armed| armed.due <= key.due)
    {
        return None;
    }
    scheduler.armed.push(key);
    let waiting = scheduler
        .waiting
        .get_or_insert_with(|| watch::channel(()).0);
    Some(After::Timer {
        scheduler: id,
        key,
        micros: u64::try_from(key.due.saturating_sub(now)).unwrap_or(0),
        waiting: waiting.subscribe(),
    })
}

/// The timer of Tokio that waited for `ended` is over, after the timers that were due fired. Tokio waits
/// for the timer that is first now, if it does not already.
/// A timer that was taken away keeps what Tokio waits for until then, so that most timers of
/// `async.timeout`, which end before they are due, never reach Tokio.
pub(super) fn rearm(world: &mut World, scheduler: Id, ended: TimerKey) {
    let Some(found) = world.schedulers.get_mut(&scheduler) else {
        return;
    };
    let now = now_of(found);
    found.armed.retain(|armed| *armed != ended);
    if let Some(key) = found.timers.keys().next().copied() {
        let armed = arm(found, scheduler, key, now);
        world.after.extend(armed);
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
    now_of(scheduler)
}

/// The time of a scheduler that is at hand.
fn now_of(scheduler: &Scheduler) -> i64 {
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use asterion_runtime_fibers::frames::Frame;

    use super::super::super::cells::Counts;
    use super::super::super::{Clock, World};
    use super::super::run::Scheduler;
    use super::{Timer, rearm, remove_timer, set_timer};

    // [EFF-41]
    #[test]
    fn a_long_timer_is_handed_to_tokio_once_however_many_short_ones_pass() {
        let mut world = World::new();
        let counts = Arc::new(Counts::new(Frame::here()));
        let scheduler = Scheduler::new(Clock::Real, 7, 0, counts, None);
        world.schedulers.insert(1, scheduler);
        set_timer(&mut world, 1, 86_400_000_000, Timer::Wake(8));
        for _ in 0..1000 {
            let short = set_timer(&mut world, 1, 10, Timer::Wake(9));
            remove_timer(&mut world, 1, short);
            rearm(&mut world, 1, short);
        }
        assert_eq!(world.after.len(), 1001);
        assert_eq!(world.schedulers.get(&1).unwrap().armed.len(), 1);
    }
}
