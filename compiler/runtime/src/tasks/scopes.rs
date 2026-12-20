//! Tasks and scopes: how they start, end, wake, and are cancelled (EFF-21, EFF-35, EFF-36,
//! EFF-46).

use std::collections::BTreeSet;
use std::mem;
use std::sync::Arc;

pub(super) use super::cancel::{cancel_scope, cancel_task, first_failure, time_up};
use super::cells::Cell;
use super::scheduler::{self, Place, Timer, TimerKey};
use super::waking::wake_waiter;
pub(super) use super::waking::{suspended, take_turns, wait_for, waits, wake};
use asterion_abi::PANICKED;
use asterion_runtime_fibers::calls;
use asterion_runtime_fibers::fibers::{Caught, Results};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::caught;
use asterion_runtime_panics::failure;

use super::{Id, Native, Running, World, answer, cancelled, channels, native, option};

/// A task.
pub(super) struct Task {
    pub(super) scheduler: Id,
    /// The scope that it belongs to; none for the first task of a scheduler.
    pub(super) scope: Option<Id>,
    /// Its number for the message of EFF-43: 0 for the first task, which the body of a scope
    /// shares with the task that opened it.
    pub(super) number: u64,
    pub(super) code: Code,
    /// What changes while it runs and waits.
    pub(super) cell: Arc<Cell>,
    /// The scope that it waits for.
    pub(super) child: Option<Id>,
    /// The tasks that wait for it.
    pub(super) waiters: Vec<Id>,
    pub(super) outcome: Option<Outcome>,
    /// Whether its result is an object.
    pub(super) results: Results,
    /// Whether an object of the program refers to it.
    pub(super) held: bool,
    /// Whether it runs inside of `catch_panic`, so that its panic unwinds to its scope (MOD-30).
    pub(super) caught: Caught,
}

/// What a new task is.
pub(super) struct NewTask {
    pub(super) scope: Option<Id>,
    /// Its number for the message of EFF-43.
    pub(super) number: u64,
    pub(super) code: Code,
    /// Whether its result is an object.
    pub(super) results: Results,
}

impl Task {
    /// A new task with the number `id` for a scheduler, which is ready to start.
    pub(super) fn new(world: &World, id: Id, scheduler: Id, new: NewTask) -> Task {
        let found = world.schedulers.get(&scheduler);
        let Some(found) = found else {
            failure::panic("a task of a scheduler that has ended")
        };
        let cell = Cell::new(id, scheduler, found.clock, Arc::clone(&found.active));
        Task {
            scheduler,
            scope: new.scope,
            number: new.number,
            code: new.code,
            cell,
            child: None,
            waiters: Vec::new(),
            outcome: None,
            results: new.results,
            held: false,
            caught: Caught::No,
        }
    }

    /// The stop signal that cancels it: the address of its fiber, which only it has.
    pub(super) fn signal(&self) -> u64 {
        self.cell.signal()
    }
}

/// The code of a task.
pub(super) enum Code {
    /// A closure of the program, which has not started.
    Closure(Closure),
    /// Code of the runtime library, which has not started.
    Rust(Box<dyn FnOnce() -> Pair + Send>),
    /// It started on a fiber, which its cell has.
    Started,
    /// It ended.
    Ended,
}

/// A closure that a task calls, with what it calls it with. The task holds all of them.
pub(super) struct Closure {
    pub(super) function: u64,
    pub(super) handlers: u64,
    pub(super) argument: Option<u64>,
}

impl Closure {
    /// Calls the closure, and then lets go of it.
    pub(super) fn call(self) -> Pair {
        let arguments: Vec<u64> = self.argument.into_iter().collect();
        let ended = calls::call(self.function, self.handlers, &arguments);
        self.release();
        ended
    }

    fn release(self) {
        objects::release(self.function);
        objects::release(self.handlers);
        if let Some(argument) = self.argument {
            objects::release(argument);
        }
    }
}

/// Where a task is.
#[derive(Debug, Clone, Copy)]
pub(super) enum State {
    Ready,
    Running,
    Waiting(Reason),
    Done,
}

/// What a task waits for.
#[derive(Debug, Clone, Copy)]
pub(super) enum Reason {
    Timer(TimerKey),
    Task(Id),
    Scope,
    Lock(Id),
    Send(Id),
    Receive(Id),
    /// The turn of a handler (EFF-33), which a cancelled task still waits for.
    Turn,
    /// Work outside of the program, such as input or output.
    Outside(Id),
}

/// Whether a task is cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cancel {
    No,
    /// It stops at its next operation of `Async`.
    Asked,
    /// It got its stop signal, and its deferred code runs.
    Unwinding,
}

/// How a task ended.
#[derive(Debug, Clone, Copy)]
pub(super) enum Outcome {
    Value(u64),
    Cancelled,
    Failed(Pair),
}

/// A scope, or the time of `async.timeout`.
pub(super) struct Scope {
    pub(super) scheduler: Id,
    /// The task that waits for it.
    parent: Id,
    pub(super) handlers: u64,
    pub(super) tasks: BTreeSet<Id>,
    pub(super) body: Id,
    result: Option<u64>,
    results: Results,
    pub(super) timeout: Timeout,
    pub(super) phase: Phase,
    /// Whether a task of it waited, so that the task that opened it goes on after the others.
    pub(super) suspended: bool,
    failure: Option<Pair>,
    pub(super) channels: Vec<Id>,
    pub(super) publishers: Vec<Id>,
    /// Whether it was opened inside of `catch_panic`, which its tasks then run inside of.
    caught: Caught,
}

/// Whether a scope is the time of `async.timeout`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Timeout {
    None,
    Running(Option<TimerKey>),
    Up,
}

/// How far a scope is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Open,
    Cancelling,
}

/// What `async.scope` or `async.timeout` runs.
pub(super) struct Opening {
    pub(super) body: u64,
    pub(super) handlers: u64,
    /// The milliseconds of `async.timeout`.
    pub(super) limit: Option<i64>,
    pub(super) results: Results,
}

/// Opens a scope whose body runs next, while the task that opened it waits.
pub(super) fn open(world: &mut World, running: &Running, opening: &Opening) {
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

/// The task that waits for the scope of a task: the one that opened it.
pub(super) fn parent_of(world: &World, task: Id) -> Option<Id> {
    let scope = world.tasks.get(&task)?.scope?;
    world.scopes.get(&scope).map(|found| found.parent)
}

/// Starts a task in a scope, and gives back its object.
pub(super) fn spawn(world: &mut World, scope: Id, closure: u64, results: Results) -> u64 {
    let Some(found) = world.scopes.get(&scope) else {
        failure::panic("the scope has already ended")
    };
    let scheduler = found.scheduler;
    let handlers = found.handlers;
    let phase = found.phase;
    let caught = found.caught;
    let task = world.next();
    if phase == Phase::Cancelling {
        let new = NewTask {
            scope: Some(scope),
            number: 0,
            code: Code::Ended,
            results,
        };
        let mut ended = Task::new(world, task, scheduler, new);
        ended.cell.hot().state = State::Done;
        ended.outcome = Some(Outcome::Cancelled);
        ended.held = true;
        world.tasks.insert(task, ended);
        return native(Native::Task, task);
    }
    objects::retain(closure);
    objects::retain(handlers);
    world.hand_over(scheduler, closure, Results::Objects);
    let code = Code::Closure(Closure {
        function: closure,
        handlers,
        argument: None,
    });
    let number = world.schedulers.get_mut(&scheduler).map_or(0, |found| {
        found.spawned += 1;
        found.spawned
    });
    let new = NewTask {
        scope: Some(scope),
        number,
        code,
        results,
    };
    let mut created = Task::new(world, task, scheduler, new);
    created.held = true;
    created.caught = caught;
    world.tasks.insert(task, created);
    if let Some(found) = world.scopes.get_mut(&scope) {
        found.tasks.insert(task);
    }
    scheduler::ready(world, task, Place::Back);
    native(Native::Task, task)
}

/// Whether the code that runs now is inside of `catch_panic`.
pub(super) fn caught_now() -> Caught {
    if caught::active() {
        Caught::Yes
    } else {
        Caught::No
    }
}

/// A task ended with its result or a stop signal.
pub(super) fn ended(world: &mut World, task: Id, ended: Pair) {
    let signal = world.tasks.get(&task).map_or(0, Task::signal);
    let outcome = if ended.status == 0 {
        Outcome::Value(ended.value)
    } else if ended.status == signal {
        Outcome::Cancelled
    } else {
        Outcome::Failed(ended)
    };
    finish(world, task, outcome);
}

/// A task ended: its scope and the tasks that wait for it learn how.
pub(super) fn finish(world: &mut World, task: Id, outcome: Outcome) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    found.cell.hot().state = State::Done;
    found.code = Code::Ended;
    found.child = None;
    let scope = found.scope;
    let results = found.results;
    let waiters = mem::take(&mut found.waiters);
    if let Outcome::Value(value) = outcome {
        let scheduler = found.scheduler;
        world.hand_over(scheduler, value, results);
    }
    let mut kept = outcome;
    let mut dropped = None;
    if let Some(scope) = scope.and_then(|scope| world.scopes.get_mut(&scope)) {
        scope.tasks.remove(&task);
        match outcome {
            Outcome::Value(value) if scope.body == task => {
                scope.result = Some(value);
                scope.suspended |= !scope.tasks.is_empty();
                kept = Outcome::Cancelled;
            }
            Outcome::Failed(failed) => {
                // The first failure goes on, but a panic goes on in place of a `Fail` (EFF-35).
                let (first, other) = first_failure(scope.failure, failed);
                scope.failure = Some(first);
                dropped = other;
            }
            Outcome::Value(_) | Outcome::Cancelled => {}
        }
    }
    if let Some(failed) = dropped {
        world.drop_failure(failed);
    }
    if let (Some(scope), Outcome::Failed(_)) = (scope, outcome) {
        cancel_scope(world, scope);
    }
    for waiter in waiters {
        wake_waiter(world, waiter, outcome, results);
    }
    keep(world, task, kept);
    if let Some(scope) = scope
        && world
            .scopes
            .get(&scope)
            .is_some_and(|scope| scope.tasks.is_empty())
    {
        finish_scope(world, scope);
    }
}

/// Keeps how a task ended while its object or scheduler needs it, and otherwise lets go of it.
fn keep(world: &mut World, task: Id, outcome: Outcome) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    if found.held {
        found.outcome = Some(outcome);
        return;
    }
    let results = found.results;
    world.tasks.remove(&task);
    if let Outcome::Value(value) = outcome {
        world.release(value, results);
    }
}

/// The object of a task was freed.
pub(super) fn let_go(world: &mut World, task: Id) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    found.held = false;
    let state = found.cell.hot().state;
    if let (State::Done, Some(outcome)) = (state, found.outcome) {
        keep(world, task, outcome);
    }
}

/// All tasks of a scope ended: the task that opened it goes on.
fn finish_scope(world: &mut World, scope: Id) {
    let Some(ended) = world.scopes.remove(&scope) else {
        return;
    };
    for channel in &ended.channels {
        channels::drop_channel(world, *channel);
    }
    for publisher in &ended.publishers {
        channels::drop_publisher(world, *publisher);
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
