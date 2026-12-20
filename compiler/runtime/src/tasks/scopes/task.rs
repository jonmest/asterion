//! Tasks in the table: their code, their state, why they wait, how they ended, and starting and
//! ending them.

use std::mem;
use std::sync::Arc;

use asterion_runtime_fibers::calls;
use asterion_runtime_fibers::fibers::{Caught, Results};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::cells::Cell;
use super::super::scheduler::{self, Place, TimerKey};
use super::super::waking::wake_waiter;
use super::super::{Id, Native, World, native};
use super::cancel::{cancel_scope, first_failure};
use super::scope::{Phase, finish_scope};

/// A task.
pub(crate) struct Task {
    pub(crate) scheduler: Id,
    /// The scope that it belongs to; none for the first task of a scheduler.
    pub(crate) scope: Option<Id>,
    /// Its number for the message of EFF-43: 0 for the first task, which the body of a scope
    /// shares with the task that opened it.
    pub(crate) number: u64,
    pub(crate) code: Code,
    /// What changes while it runs and waits.
    pub(crate) cell: Arc<Cell>,
    /// The scope that it waits for.
    pub(crate) child: Option<Id>,
    /// The tasks that wait for it.
    pub(crate) waiters: Vec<Id>,
    pub(crate) outcome: Option<Outcome>,
    /// Whether its result is an object.
    pub(crate) results: Results,
    /// Whether an object of the program refers to it.
    pub(crate) held: bool,
    /// Whether it runs inside of `catch_panic`, so that its panic unwinds to its scope (MOD-30).
    pub(crate) caught: Caught,
}

/// What a new task is.
pub(crate) struct NewTask {
    pub(crate) scope: Option<Id>,
    /// Its number for the message of EFF-43.
    pub(crate) number: u64,
    pub(crate) code: Code,
    /// Whether its result is an object.
    pub(crate) results: Results,
}

impl Task {
    /// A new task with the number `id` for a scheduler, which is ready to start.
    pub(crate) fn new(world: &World, id: Id, scheduler: Id, new: NewTask) -> Task {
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
    pub(crate) fn signal(&self) -> u64 {
        self.cell.signal()
    }
}

/// The code of a task.
pub(crate) enum Code {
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
pub(crate) struct Closure {
    pub(crate) function: u64,
    pub(crate) handlers: u64,
    pub(crate) argument: Option<u64>,
}

impl Closure {
    /// Calls the closure, and then lets go of it.
    pub(crate) fn call(self) -> Pair {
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
pub(crate) enum State {
    Ready,
    Running,
    Waiting(Reason),
    Done,
}

/// What a task waits for.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Reason {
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
pub(crate) enum Cancel {
    No,
    /// It stops at its next operation of `Async`.
    Asked,
    /// It got its stop signal, and its deferred code runs.
    Unwinding,
}

/// How a task ended.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Outcome {
    Value(u64),
    Cancelled,
    Failed(Pair),
}

/// The task that waits for the scope of a task: the one that opened it.
pub(crate) fn parent_of(world: &World, task: Id) -> Option<Id> {
    let scope = world.tasks.get(&task)?.scope?;
    world.scopes.get(&scope).map(|found| found.parent)
}

/// Starts a task in a scope, and gives back its object.
pub(crate) fn spawn(world: &mut World, scope: Id, closure: u64, results: Results) -> u64 {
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

/// A task ended with its result or a stop signal.
pub(crate) fn ended(world: &mut World, task: Id, ended: Pair) {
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
pub(crate) fn finish(world: &mut World, task: Id, outcome: Outcome) {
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
pub(crate) fn let_go(world: &mut World, task: Id) {
    let Some(found) = world.tasks.get_mut(&task) else {
        return;
    };
    found.held = false;
    let state = found.cell.hot().state;
    if let (State::Done, Some(outcome)) = (state, found.outcome) {
        keep(world, task, outcome);
    }
}
