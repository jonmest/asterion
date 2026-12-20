//! Tasks, scopes, timers, locks, and channels (EFF-21 to EFF-24, EFF-32, EFF-36, EFF-43, EFF-46
//! to EFF-48).
//!
//! Each task runs on a fiber of its own. The scheduler of `async.simulate` runs the tasks that are
//! ready one after the other, on the stack that started it, in a fixed order. The scheduler of
//! `main` hands every task that becomes ready to the threads of Tokio, one for each processor
//! core, so tasks run at the same time; the first `async.scope` of `main` waits until its body
//! ended. When a task waits, it notes what it waits for, and its fiber is put aside until a
//! scheduler goes on with it, on any thread. A scheduler can run inside a task of another one:
//! then a wait of the outer scheduler puts the inner one aside as a whole.
//!
//! Everything lives in one table under a lock, under numbers, so that what the program sees does
//! not depend on addresses. The lock is never held while code of the program runs. Sends,
//! receives, and the wakes that they cause do not take it: a channel and the part of a task that
//! changes while it runs have locks of their own (`cells`). What a value reaches is marked shared
//! when a task of `main` hands it to another task, so that its counts change atomically from then
//! on (the scheme of Lean 4, decision 0027).

mod cancel;
mod cells;
mod channels;
mod exports;
mod lines;
mod locks;
mod outside;
mod scheduler;
mod scopes;
mod turns;
mod waking;

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::mem;
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex, PoisonError};

use asterion_abi::{
    COUNT, FAILED, FIBER_MARK, Kind, MASK, PANICKED, SHAPE, SYSTEM_ASYNC, Shape, TOKEN_MARK,
};

pub(crate) use exports::{
    ast_async_alone, ast_async_channel, ast_async_check, ast_async_close, ast_async_lock,
    ast_async_publish, ast_async_publisher, ast_async_receive, ast_async_scope, ast_async_send,
    ast_async_simulate, ast_async_sleep, ast_async_spawn, ast_async_subscribe,
    ast_async_subscribers, ast_async_timeout, ast_async_try_send, ast_async_wait, ast_defer_enter,
    ast_defer_leave, defers_now, restore_defers,
};
pub(crate) use outside::{Parked, cancel_task, park, stop_main};
pub(crate) use scheduler::tokio;
pub(crate) use turns::{ast_turn_give, ast_turn_new, ast_turn_take};

use crate::exports::find_handler;
use crate::fibers::{self, Results};
use crate::table::Pair;
use crate::{failure, memory, objects, values};

/// The number of a scheduler, task, scope, lock, channel, or publisher.
type Id = u64;

/// What a value of the runtime library is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Native {
    Task,
    Scope,
    Lock,
    Channel,
    Publisher,
    Turn,
}

impl Native {
    const ALL: [Native; 6] = [
        Native::Task,
        Native::Scope,
        Native::Lock,
        Native::Channel,
        Native::Publisher,
        Native::Turn,
    ];

    fn code(self) -> u64 {
        match self {
            Native::Task => 1,
            Native::Scope => 2,
            Native::Lock => 3,
            Native::Channel => 4,
            Native::Publisher => 5,
            Native::Turn => 6,
        }
    }
}

/// Everything that the tasks use.
struct World {
    /// The last number given out.
    last: Id,
    schedulers: BTreeMap<Id, scheduler::Scheduler>,
    tasks: BTreeMap<Id, scopes::Task>,
    scopes: BTreeMap<Id, scopes::Scope>,
    locks: BTreeMap<Id, locks::Lock>,
    channels: BTreeMap<Id, Arc<channels::Channel>>,
    publishers: BTreeMap<Id, channels::Publisher>,
    /// The tasks that wait for the turn of a handler, by the number of the turn.
    turns: BTreeMap<Id, VecDeque<Id>>,
    /// The work outside of the program that tasks wait for.
    outside: BTreeMap<Id, outside::Work>,
    /// Objects to let go of once the table is no longer locked.
    released: Vec<u64>,
    /// What to do once the table is no longer locked.
    after: Vec<After>,
    /// The tasks and channels that the schedulers of `main` numbered, which the next one goes on
    /// from: for the program, they are one scheduler.
    numbered: Numbered,
}

/// How many tasks and channels were numbered.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Numbered {
    tasks: u64,
    channels: u64,
}

/// What happens once the table is no longer locked.
enum After {
    /// A timer of `main` is due after this many milliseconds.
    Timer {
        scheduler: Id,
        key: scheduler::TimerKey,
        millis: u64,
    },
    /// The first task of a scheduler of `main` ended, or every task waits.
    Done(SyncSender<scheduler::Finish>, scheduler::Finish),
}

impl World {
    const fn new() -> World {
        World {
            last: 0,
            schedulers: BTreeMap::new(),
            tasks: BTreeMap::new(),
            scopes: BTreeMap::new(),
            locks: BTreeMap::new(),
            channels: BTreeMap::new(),
            publishers: BTreeMap::new(),
            turns: BTreeMap::new(),
            outside: BTreeMap::new(),
            released: Vec::new(),
            after: Vec::new(),
            numbered: Numbered {
                tasks: 0,
                channels: 0,
            },
        }
    }

    fn next(&mut self) -> Id {
        self.last += 1;
        self.last
    }

    /// Marks a value that a task hands to others as shared, when the tasks of the scheduler run at
    /// the same time: a value of a simulation stays on its thread.
    fn hand_over(&self, scheduler: Id, value: u64, results: Results) {
        let clock = self.schedulers.get(&scheduler).map(|found| found.clock);
        if results == Results::Objects && clock == Some(Clock::Real) {
            objects::share(value);
        }
    }

    /// Lets go of the value of a failure that no one catches, because the failure of another task
    /// of the scope went on first (EFF-35). The stop signal says whether the value is an object:
    /// the text of a failure for the handlers of the system, or the mark in the place of a token,
    /// or the fiber of a `handle`.
    fn drop_failure(&mut self, failed: Pair) {
        self.release(failed.value, stop_results(failed));
    }

    /// Lets go of a value later, if it is an object.
    fn release(&mut self, value: u64, results: Results) {
        if results == Results::Objects {
            self.released.push(value);
        }
    }
}

/// A task that runs on this thread, and its scheduler.
#[derive(Clone)]
struct Running {
    scheduler: Id,
    task: Id,
    clock: Clock,
    cell: Arc<cells::Cell>,
}

/// Whether a scheduler has the time of the machine or of a simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clock {
    Real,
    Simulated,
}

/// Whose `Async` an operation belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The handler of `main`: the real scheduler that runs, if any.
    Real,
    /// The scheduler of an `async.simulate`.
    Simulated(Id),
}

static WORLD: Mutex<World> = Mutex::new(World::new());

thread_local! {
    /// The tasks whose code runs on this thread, the innermost last.
    static RUNNING: RefCell<Vec<Running>> = const { RefCell::new(Vec::new()) };
}

/// Does something with the table, and then does what it put aside: lets go of objects, and starts
/// tasks and timers of `main`.
fn with<R>(change: impl FnOnce(&mut World) -> R) -> R {
    let (result, released, after) = {
        let mut world = WORLD.lock().unwrap_or_else(PoisonError::into_inner);
        let result = change(&mut world);
        let released = mem::take(&mut world.released);
        let after = mem::take(&mut world.after);
        (result, released, after)
    };
    for object in released {
        objects::release(object);
    }
    for action in after {
        scheduler::after(action);
    }
    result
}

// The thread of a task can change while it waits, so no function that reads a value of the thread
// may run across a wait: these functions each read it anew.

/// Notes that a task runs on this thread.
#[inline(never)]
fn enter(running: Running) {
    RUNNING.with_borrow_mut(|tasks| tasks.push(running));
}

/// Notes that the innermost task on this thread stopped running.
#[inline(never)]
fn leave() {
    RUNNING.with_borrow_mut(Vec::pop);
}

/// The innermost task that runs on this thread and meets the condition.
#[inline(never)]
fn innermost(wanted: &dyn Fn(&Running) -> bool) -> Option<Running> {
    RUNNING.with_borrow(|running| running.iter().rev().find(|found| wanted(found)).cloned())
}

/// The task that runs for the target on this thread, and its scheduler.
fn current(target: Target) -> Option<Running> {
    innermost(&|found| match target {
        Target::Real => found.clock == Clock::Real,
        Target::Simulated(scheduler) => found.scheduler == scheduler,
    })
}

/// The task that runs on this thread, and then each task that waits for the scope of the one
/// before. Empty outside of tasks.
pub(crate) fn lineage() -> Vec<u64> {
    let Some(innermost) = RUNNING.with_borrow(|running| running.last().map(|found| found.task))
    else {
        return Vec::new();
    };
    with(|world| {
        let mut tasks = vec![innermost];
        let mut task = innermost;
        while let Some(parent) = scopes::parent_of(world, task) {
            tasks.push(parent);
            task = parent;
        }
        tasks
    })
}

/// The task that runs on this thread, if one does, without the lock of the table.
pub(crate) fn running_task() -> Option<u64> {
    RUNNING.with_borrow(|running| running.last().map(|found| found.task))
}

/// Whether a task of `main` runs on this thread, which `park` would put aside.
pub(crate) fn in_task() -> bool {
    current(Target::Real).is_some()
}

/// The task that runs for the scheduler on this thread.
fn current_of(scheduler: Id) -> Option<Running> {
    innermost(&|found| found.scheduler == scheduler)
}

/// Whose `Async` the handler under the key is. Panics for a handler that the program wrote.
fn target_of(handlers: u64, key: u64) -> Target {
    let handler = find_handler(handlers, key).unwrap_or(0);
    if handler == 0 || shape(handler).is_none_or(|shape| shape.tag != SYSTEM_ASYNC) {
        failure::panic("tasks cannot run under a handler for `Async` alone");
    }
    closure_target(objects::field(handler, 0))
}

/// Whose `Async` the closure of `sleep` is.
fn closure_target(closure: u64) -> Target {
    if objects::field_count(closure) > 1 {
        Target::Simulated(objects::field(closure, 1))
    } else {
        Target::Real
    }
}

fn shape(object: u64) -> Option<Shape> {
    Shape::from_word(memory::read(object, SHAPE))
}

/// Whether the value of a stop with the signal is an object: the text of a failure for the
/// handlers of the system, or what the mark in the place of a token, or the fiber of a `handle`,
/// says. The signal is not 0.
fn stop_results(stop: Pair) -> Results {
    let signal = stop.status;
    if signal == FAILED {
        return Results::Objects;
    }
    // The message of a panic is text, but a panic further out has none (MOD-30).
    if signal == PANICKED {
        return if stop.value == 0 {
            Results::Numbers
        } else {
            Results::Objects
        };
    }
    let mark = memory::read(signal, 0);
    if mark == FIBER_MARK {
        fibers::results_of(signal)
    } else if mark == TOKEN_MARK | 1 {
        Results::Objects
    } else {
        Results::Numbers
    }
}

/// The answer that stops a task that is cancelled: its own signal (EFF-36).
fn cancelled(fiber: u64) -> Pair {
    Pair {
        value: 0,
        status: fiber,
    }
}

/// An answer with a value.
fn answer(value: u64) -> Pair {
    Pair { value, status: 0 }
}

/// Puts the task aside until its scheduler goes on with it, and gives back the answer.
fn suspend(running: &Running) -> Pair {
    let Some(answer) = fibers::wait(running.scheduler) else {
        failure::panic("a task waited outside of its fiber")
    };
    match running.cell.answered(answer) {
        Some(message) => failure::raised(message),
        None => answer,
    }
}

/// A new value of the runtime library.
fn native(what: Native, id: Id) -> u64 {
    let object = objects::allocate(40);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 2,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), what.code());
    memory::write(object, objects::field_offset(1), id);
    object
}

/// A new value for a channel, which holds a reference to the channel itself.
fn channel_object(channel: Arc<channels::Channel>) -> u64 {
    let object = objects::allocate(48);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 3,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), Native::Channel.code());
    memory::write(object, objects::field_offset(1), channel.id);
    let pointer = memory::address(Arc::into_raw(channel).cast_mut());
    memory::write(object, objects::field_offset(2), pointer);
    object
}

/// The channel of a value for one, with a reference of its own.
fn channel_from(object: u64) -> Arc<channels::Channel> {
    id_of(object, Native::Channel);
    let pointer = memory::pointer::<channels::Channel>(objects::field(object, 2)).cast_const();
    // SAFETY: the value holds a reference to the channel from `channel_object` until it is freed.
    unsafe { Arc::increment_strong_count(pointer) };
    // SAFETY: as above; the count was just raised for this reference.
    unsafe { Arc::from_raw(pointer) }
}

/// Takes back the reference that a value for a channel holds, when the value is freed.
fn channel_of(object: u64) -> Arc<channels::Channel> {
    let pointer = memory::pointer::<channels::Channel>(objects::field(object, 2)).cast_const();
    // SAFETY: the value held this reference from `channel_object`, and is freed now.
    unsafe { Arc::from_raw(pointer) }
}

/// The number of a value of the runtime library, which has to be of the kind.
fn id_of(object: u64, what: Native) -> Id {
    if objects::field(object, 0) != what.code() {
        failure::panic("a value of the runtime library of another kind");
    }
    objects::field(object, 1)
}

/// Lets go of what a value of the runtime library holds, when its object is freed.
pub(crate) fn freed(object: u64) {
    let code = objects::field(object, 0);
    let id = objects::field(object, 1);
    let Some(what) = Native::ALL.into_iter().find(|what| what.code() == code) else {
        return;
    };
    if what == Native::Channel {
        drop(channel_of(object));
    }
    with(|world| match what {
        Native::Task => scopes::let_go(world, id),
        Native::Scope => {}
        Native::Lock => {
            world.locks.remove(&id);
        }
        Native::Channel => channels::let_go(world, id),
        Native::Publisher => channels::let_go_publisher(world, id),
        Native::Turn => {
            world.turns.remove(&id);
        }
    });
}

/// An `Option`: `Some` with the value, or `None`.
fn option(value: Option<u64>, results: Results) -> u64 {
    match value {
        Some(value) => values::fields(0, &[value], u64::from(results == Results::Objects)),
        None => values::fields(1, &[], 0),
    }
}

/// Whether a word from compiled code says that values are objects.
fn results(objects: u64) -> Results {
    if objects == 0 {
        Results::Numbers
    } else {
        Results::Objects
    }
}
