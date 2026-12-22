//! Tasks: their code, their state, why they wait, how they ended, and starting and ending them.
//!
//! A task starts and ends without the table when nothing waits for it, it does not fail, and it is
//! not the body of its scope: as the task of each request of a web server does.

use std::mem;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use asterion_runtime_fibers::calls;
use asterion_runtime_fibers::fibers::{Caught, Results};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::caught;

use super::super::cells::{self, Cell, NewTask};
use super::super::kept;
use super::super::outside::Work;
use super::super::scheduler::{Place, TimerKey};
use super::super::waking::{wake_waiter, wake_waiter_alone};
use super::super::{Clock, Id, Native, World, hand_over, native, registry, with};
use super::cancel::{cancel_scope, first_failure};
use super::scope::{Scope, finish_scope};

/// Whether the code that runs now is inside of `catch_panic`.
pub(crate) fn caught_now() -> Caught {
    if caught::active() {
        Caught::Yes
    } else {
        Caught::No
    }
}

/// The code of a task.
pub(crate) enum Code {
    /// A closure of the program, which has not started.
    Closure(Closure),
    /// Code of the runtime library, which has not started.
    Rust(Box<dyn FnOnce() -> Pair + Send>),
    /// It started on a fiber.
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

    pub(super) fn release(self) {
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
    Outside(Work),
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

/// Starts a task in a scope, and gives back its object. A scope whose tasks are cancelled gets a
/// task that never starts.
pub(crate) fn spawn(scope: &Arc<Scope>, closure: u64, results: Results) -> u64 {
    let task = begin(scope, closure, results, Held::Yes);
    native(Native::Task, task)
}

/// Starts a task in a scope that nothing waits for, whose result is `()`.
pub(crate) fn start(scope: &Arc<Scope>, closure: u64) {
    begin(scope, closure, Results::Numbers, Held::No);
}

/// Whether an object of the program refers to a new task.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    Yes,
    No,
}

/// Starts a task in a scope, and gives back its number.
fn begin(scope: &Arc<Scope>, closure: u64, results: Results, held: Held) -> Id {
    let task = registry::next();
    let origin = &scope.origin;
    let mut new = NewTask {
        scope: Some(Arc::clone(scope)),
        number: 0,
        code: Code::Ended,
        results,
        caught: scope.caught,
        held: held == Held::Yes,
    };
    if scope.is_cancelling() {
        let ended = Cell::new(task, origin, new);
        never_starts(&ended);
        if held == Held::Yes {
            registry::add_task(&ended);
        }
        return task;
    }
    objects::retain(closure);
    objects::retain(scope.handlers);
    hand_over(origin.clock, closure, Results::Objects);
    new.code = Code::Closure(Closure {
        function: closure,
        handlers: scope.handlers,
        argument: None,
    });
    new.number = origin.counts.spawned.fetch_add(1, Ordering::Relaxed) + 1;
    let created = Cell::new(task, origin, new);
    kept::spread(&created);
    registry::add_task(&created);
    if scope.join(task) {
        let woken = created.queue(&mut created.hot(), Place::Back);
        cells::schedule(woken.into_iter().collect());
    } else if let Some(closure) = never_starts(&created) {
        // The scope was cancelled at the same moment, on another thread.
        closure.release();
        if held == Held::No {
            registry::remove_task(task);
        }
    }
    task
}

/// Ends a task that has not started as cancelled, and gives back its closure.
fn never_starts(task: &Cell) -> Option<Closure> {
    let mut hot = task.hot();
    hot.state = State::Done;
    hot.outcome = Some(Outcome::Cancelled);
    match mem::replace(&mut hot.code, Code::Ended) {
        Code::Closure(closure) => Some(closure),
        Code::Rust(_) | Code::Started | Code::Ended => None,
    }
}

/// A task ended with its result or a stop signal.
pub(crate) fn ended(task: &Arc<Cell>, ended: Pair) {
    if ended.status == 0 && end_alone(task, ended.value) {
        return;
    }
    with(|world| {
        let signal = task.hot().fiber;
        let outcome = if ended.status == 0 {
            Outcome::Value(ended.value)
        } else if ended.status == signal {
            Outcome::Cancelled
        } else {
            Outcome::Failed(ended)
        };
        finish(world, task, outcome);
    });
}

/// Ends a task of `main` with its value without the table, if it is not the body of its scope, and
/// wakes the tasks that wait for it. Gives back whether it did. The table is locked only if it was
/// the last task of its scope. A task that waits for it notes that it waits, and then takes the lock
/// of the task to look whether it ended or to add itself to the waiters, so it either finds the
/// value or is found here, waiting (`wait_for_alone`).
fn end_alone(task: &Cell, value: u64) -> bool {
    let Some(scope) = &task.scope else {
        return false;
    };
    if task.clock != Clock::Real || scope.body == task.id {
        return false;
    }
    hand_over(task.clock, value, task.results);
    let (kept, waiters) = {
        let mut hot = task.hot();
        hot.state = State::Done;
        hot.code = Code::Ended;
        hot.child = None;
        if hot.held {
            hot.outcome = Some(Outcome::Value(value));
        }
        (hot.held, mem::take(&mut hot.waiters))
    };
    let left = scope.leave(task.id);
    for waiter in waiters {
        wake_waiter_alone(waiter, value, task.results);
    }
    if !kept {
        registry::remove_task(task.id);
        if task.results == Results::Objects {
            objects::release(value);
        }
    }
    if left == Some(0) {
        with(|world| finish_scope(world, scope));
    }
    true
}

/// A task ended: its scope and the tasks that wait for it learn how.
pub(crate) fn finish(world: &mut World, task: &Cell, outcome: Outcome) {
    let waiters = {
        let mut hot = task.hot();
        hot.state = State::Done;
        hot.code = Code::Ended;
        hot.child = None;
        mem::take(&mut hot.waiters)
    };
    let results = task.results;
    if let Outcome::Value(value) = outcome {
        hand_over(task.clock, value, results);
    }
    let (kept, left) = leave_scope(world, task, outcome);
    if let (Some(scope), Outcome::Failed(_)) = (&task.scope, outcome) {
        cancel_scope(world, scope);
    }
    for waiter in waiters {
        wake_waiter(world, waiter, outcome, results);
    }
    keep(world, task, kept);
    if left == Some(0)
        && let Some(scope) = &task.scope
    {
        finish_scope(world, scope);
    }
}

/// Takes a task that ended out of its scope, which keeps the value of its body and its first
/// failure. Gives back how the task ended for its object, and how many tasks the scope has left.
fn leave_scope(world: &mut World, task: &Cell, outcome: Outcome) -> (Outcome, Option<u64>) {
    let Some(scope) = &task.scope else {
        return (outcome, None);
    };
    let left = scope.leave(task.id);
    let mut kept = outcome;
    let dropped = {
        let mut details = scope.details();
        match outcome {
            Outcome::Value(value) if scope.body == task.id => {
                details.result = Some(value);
                details.suspended |= left.is_some_and(|left| left > 0);
                kept = Outcome::Cancelled;
                None
            }
            Outcome::Failed(failed) => {
                // The first failure goes on, but a panic goes on in place of a `Fail` (EFF-35).
                let (first, other) = first_failure(details.failure, failed);
                details.failure = Some(first);
                other
            }
            Outcome::Value(_) | Outcome::Cancelled => None,
        }
    };
    if let Some(failed) = dropped {
        world.drop_failure(failed);
    }
    (kept, left)
}

/// Keeps how a task ended while its object needs it, and otherwise lets go of it.
fn keep(world: &mut World, task: &Cell, outcome: Outcome) {
    {
        let mut hot = task.hot();
        if hot.held {
            hot.outcome = Some(outcome);
            return;
        }
    }
    registry::remove_task(task.id);
    if let Outcome::Value(value) = outcome {
        world.release(value, task.results);
    }
}

/// The object of a task was freed. A task that ended lets go of its value.
pub(crate) fn let_go(task: Id) {
    let Some(found) = registry::task(task) else {
        return;
    };
    let outcome = {
        let mut hot = found.hot();
        hot.held = false;
        match hot.state {
            State::Done => hot.outcome.take(),
            State::Ready | State::Running | State::Waiting(_) => None,
        }
    };
    let Some(outcome) = outcome else {
        return;
    };
    registry::remove_task(task);
    if let Outcome::Value(value) = outcome
        && found.results == Results::Objects
    {
        objects::release(value);
    }
}
