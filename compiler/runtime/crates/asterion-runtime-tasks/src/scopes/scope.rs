//! Scopes: opening one, the tasks that it waits for, and its end, when all of them ended.

use std::collections::BTreeSet;

use asterion_abi::PANICKED;
use asterion_runtime_fibers::fibers::{Caught, Results};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::caught;

use super::super::publishers;
use super::super::scheduler::{self, Place, Timer, TimerKey};
use super::super::waking::wake;
use super::super::{Id, Native, Running, World, answer, cancelled, channels, native, option};
use super::task::{Cancel, Closure, Code, NewTask, Reason, Task};

/// A scope, or the time of `async.timeout`.
pub(crate) struct Scope {
    pub(crate) scheduler: Id,
    /// The task that waits for it.
    pub(super) parent: Id,
    pub(crate) handlers: u64,
    pub(crate) tasks: BTreeSet<Id>,
    pub(crate) body: Id,
    pub(super) result: Option<u64>,
    pub(super) results: Results,
    pub(crate) timeout: Timeout,
    pub(crate) phase: Phase,
    /// Whether a task of it waited, so that the task that opened it goes on after the others.
    pub(crate) suspended: bool,
    pub(super) failure: Option<Pair>,
    pub(crate) channels: Vec<Id>,
    pub(crate) publishers: Vec<Id>,
    /// Whether it was opened inside of `catch_panic`, which its tasks then run inside of.
    pub(super) caught: Caught,
}

/// Whether a scope is the time of `async.timeout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Timeout {
    None,
    Running(Option<TimerKey>),
    Up,
}

/// How far a scope is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Open,
    Cancelling,
}

/// What `async.scope` or `async.timeout` runs.
pub(crate) struct Opening {
    pub(crate) body: u64,
    pub(crate) handlers: u64,
    /// The milliseconds of `async.timeout`.
    pub(crate) limit: Option<i64>,
    pub(crate) results: Results,
}

/// Opens a scope whose body runs next, while the task that opened it waits.
pub(crate) fn open(world: &mut World, running: &Running, opening: &Opening) {
    let scope = world.next();
    let body = world.next();
    objects::retain(opening.body);
    objects::retain(opening.handlers);
    objects::retain(opening.handlers);
    world.hand_over(running.scheduler, opening.body, Results::Objects);
    world.hand_over(running.scheduler, opening.handlers, Results::Objects);
    let timeout = match opening.limit {
        Some(millis) => {
            let timer = Timer::Timeout(scope);
            let key = scheduler::set_timer(world, running.scheduler, millis, timer);
            Timeout::Running(Some(key))
        }
        None => Timeout::None,
    };
    let argument = opening
        .limit
        .is_none()
        .then(|| native(Native::Scope, scope));
    let code = Code::Closure(Closure {
        function: opening.body,
        handlers: opening.handlers,
        argument,
    });
    let number = world.tasks.get(&running.task).map_or(0, |task| task.number);
    let new = NewTask {
        scope: Some(scope),
        number,
        code,
        results: opening.results,
    };
    let mut task = Task::new(world, body, running.scheduler, new);
    let caught = caught_now();
    task.caught = caught;
    world.tasks.insert(body, task);
    world.scopes.insert(
        scope,
        Scope {
            scheduler: running.scheduler,
            parent: running.task,
            handlers: opening.handlers,
            tasks: BTreeSet::from([body]),
            body,
            result: None,
            results: opening.results,
            timeout,
            phase: Phase::Open,
            suspended: false,
            failure: None,
            channels: Vec::new(),
            publishers: Vec::new(),
            caught,
        },
    );
    if let Some(parent) = world.tasks.get_mut(&running.task) {
        parent.cell.waits(Reason::Scope);
        parent.child = Some(scope);
    }
    scheduler::ready(world, body, Place::Front);
}

/// Whether the code that runs now is inside of `catch_panic`.
pub(crate) fn caught_now() -> Caught {
    if caught::active() {
        Caught::Yes
    } else {
        Caught::No
    }
}

/// All tasks of a scope ended: the task that opened it goes on.
pub(super) fn finish_scope(world: &mut World, scope: Id) {
    let Some(ended) = world.scopes.remove(&scope) else {
        return;
    };
    for channel in &ended.channels {
        channels::drop_channel(world, *channel);
    }
    for publisher in &ended.publishers {
        publishers::drop_publisher(world, *publisher);
    }
    if let Timeout::Running(Some(key)) = ended.timeout {
        scheduler::remove_timer(world, ended.scheduler, key);
    }
    world.released.push(ended.handlers);
    let Some(parent) = world.tasks.get_mut(&ended.parent) else {
        return;
    };
    parent.child = None;
    // A panic goes on also to a task that is cancelled, as it does on JavaScript (MOD-30).
    let panicked = ended
        .failure
        .is_some_and(|failed| failed.status == PANICKED);
    let hot = parent.cell.hot();
    let cancel = hot.cancel == Cancel::Asked && hot.defers == 0 && !panicked;
    let signal = hot.fiber;
    drop(hot);
    let place = if ended.suspended {
        Place::Back
    } else {
        Place::Front
    };
    let (reply, results) = match (ended.failure, cancel, ended.timeout) {
        (Some(failed), false, _) => (failed, Results::Numbers),
        (Some(failed), true, _) => {
            world.drop_failure(failed);
            (cancelled(signal), Results::Numbers)
        }
        (None, true, _) => (cancelled(signal), Results::Numbers),
        (None, false, Timeout::Up) => (answer(option(None, ended.results)), Results::Objects),
        (None, false, Timeout::Running(_)) => {
            let value = option(ended.result, ended.results);
            wake(world, ended.parent, answer(value), Results::Objects, place);
            return;
        }
        (None, false, Timeout::None) => {
            let value = ended.result.unwrap_or(0);
            wake(world, ended.parent, answer(value), ended.results, place);
            return;
        }
    };
    if let Some(value) = ended.result {
        world.release(value, ended.results);
    }
    wake(world, ended.parent, reply, results, place);
}
