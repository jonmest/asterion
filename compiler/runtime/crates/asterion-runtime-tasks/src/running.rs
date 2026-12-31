//! The tasks that run on this thread. The thread of a task can change while it waits, so the
//! functions that read the value of the thread are never inlined, and none runs across a wait.

use std::cell::RefCell;
use std::sync::Arc;

use asterion_abi::SYSTEM_ASYNC;
use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_fibers::{fibers, threads};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::handlers;

use super::Id;
use super::cells::Answered;
use super::shape;
use super::{cells, scopes, turns};

/// A task that runs on this thread, and its scheduler.
#[derive(Clone)]
pub(super) struct Running {
    pub(super) scheduler: Id,
    pub(super) task: Id,
    pub(super) clock: Clock,
    pub(super) cell: Arc<cells::Cell>,
}

impl Running {
    fn is_for(&self, target: Target) -> bool {
        match target {
            Target::Real => self.clock == Clock::Real,
            Target::Simulated(scheduler) => self.scheduler == scheduler,
        }
    }
}

/// Whether a scheduler has the time of the machine or of a simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Clock {
    Real,
    Simulated,
}

/// Whose `Async` an operation belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    /// The handler of `main`: the real scheduler that runs, if any.
    Real,
    /// The scheduler of an `async.simulated`.
    Simulated(Id),
}

thread_local! {
    /// The tasks whose code runs on this thread, the innermost last.
    static RUNNING: RefCell<Vec<Running>> = const { RefCell::new(Vec::new()) };
}

// The thread of a task can change while it waits, so no function that reads a value of the thread
// may run across a wait: these functions each read it anew.

/// Notes that a task runs on this thread.
#[inline(never)]
pub(super) fn enter(running: Running) {
    threads::runs(running.task);
    RUNNING.with_borrow_mut(|tasks| tasks.push(running));
}

/// Notes that the innermost task on this thread stopped running, and gives it back: the task whose
/// code the fiber ran last, which is another one than the task that was entered when the body of a
/// scope ran on the fiber of the task that opened it.
#[inline(never)]
pub(super) fn leave() -> Option<Running> {
    let (left, outer) = RUNNING.with_borrow_mut(|tasks| {
        let left = tasks.pop();
        (left, tasks.last().map_or(0, |outer| outer.task))
    });
    threads::runs(outer);
    left
}

/// Puts `running` in the place of the innermost task on this thread, whose fiber now runs its code.
#[inline(never)]
pub(super) fn hand_fiber_to(running: Running) {
    threads::runs(running.task);
    RUNNING.with_borrow_mut(|tasks| {
        if let Some(last) = tasks.last_mut() {
            *last = running;
        }
    });
}

/// Whether the task is the innermost one on this thread.
#[inline(never)]
pub(super) fn is_innermost_task(task: Id) -> bool {
    RUNNING.with_borrow(|running| running.last().is_some_and(|found| found.task == task))
}

/// Looks at the innermost task on this thread, without a reference to it: two atomic steps less than `innermost`, which
/// is for a task that is about to wait. The task cannot wait while `look` runs, so it is there for as long.
#[inline(never)]
pub(super) fn look<R>(look: impl FnOnce(Option<&Running>) -> R) -> R {
    RUNNING.with_borrow(|running| look(running.last()))
}

/// The same for the innermost task of a scheduler.
#[inline(never)]
pub(super) fn look_of<R>(scheduler: Id, look: impl FnOnce(Option<&Running>) -> R) -> R {
    RUNNING.with_borrow(|running| {
        let mut running = running.iter().rev();
        look(running.find(|found| found.scheduler == scheduler))
    })
}

/// The innermost task that runs on this thread and meets the condition.
#[inline(never)]
pub(super) fn innermost(wanted: &dyn Fn(&Running) -> bool) -> Option<Running> {
    RUNNING.with_borrow(|running| running.iter().rev().find(|found| wanted(found)).cloned())
}

/// Looks at the task that runs for the target on this thread, without a reference of its own. `look` neither waits nor
/// starts a task.
#[inline(never)]
pub(super) fn look_for<T>(target: Target, look: impl FnOnce(&Running) -> T) -> Option<T> {
    RUNNING.with_borrow(|running| {
        running
            .iter()
            .rev()
            .find(|found| found.is_for(target))
            .map(look)
    })
}

/// The task that runs for the target on this thread, and its scheduler.
pub(super) fn current(target: Target) -> Option<Running> {
    innermost(&|found| found.is_for(target))
}

/// The cell of the task that runs on this thread, if one does.
#[inline(never)]
pub(super) fn running_cell() -> Option<Arc<cells::Cell>> {
    RUNNING.with_borrow(|running| running.last().map(|found| Arc::clone(&found.cell)))
}

/// The task that runs on this thread, if one does, without the lock of the table.
#[must_use]
#[inline(never)]
pub fn running_task() -> Option<u64> {
    RUNNING.with_borrow(|running| running.last().map(|found| found.task))
}

/// Whether a task of `main` runs on this thread, which `park` would put aside.
#[must_use]
#[inline(never)]
pub fn in_task() -> bool {
    RUNNING.with_borrow(|running| running.iter().any(|found| found.clock == Clock::Real))
}

/// The task that runs for the scheduler on this thread.
pub(super) fn current_of(scheduler: Id) -> Option<Running> {
    innermost(&|found| found.scheduler == scheduler)
}

/// Whose `Async` the handler under the key is. Panics for a handler that the program wrote.
pub(super) fn target_of(handlers: u64, key: u64) -> Target {
    let Some(target) = system_target(handlers, key) else {
        failure::panic(
            "a task cannot start here, because a `handle` around it answers the operations of \
             `Async` itself",
        );
    };
    target
}

/// The same, and nothing for a handler that the program wrote.
pub(super) fn system_target(handlers: u64, key: u64) -> Option<Target> {
    let handler = handlers::find(handlers, key).filter(|handler| *handler != 0)?;
    let is_system = shape(handler).is_some_and(|shape| shape.tag == SYSTEM_ASYNC);
    is_system.then(|| closure_target(objects::field(handler, 0)))
}

/// Whose `Async` the closure of `sleep` is.
pub(super) fn closure_target(closure: u64) -> Target {
    if objects::field_count(closure) > 1 {
        Target::Simulated(objects::field(closure, 1))
    } else {
        Target::Real
    }
}

/// An answer with a value.
pub(super) fn answer(value: u64) -> Pair {
    Pair { value, status: 0 }
}

/// The answer that stops a task that is cancelled: its own signal (EFF-36).
pub(super) fn cancelled(fiber: u64) -> Pair {
    Pair {
        value: 0,
        status: fiber,
    }
}

/// Puts the task aside until its scheduler goes on with it, and gives back the answer. Other tasks have
/// the turns of its clauses meanwhile (EFF-33).
pub(super) fn suspend(running: &Running) -> Pair {
    suspend_to_receive(running).0
}

/// The same, and says whether the answer is an object if a channel handed it to the task (EFF-23).
pub(super) fn suspend_to_receive(running: &Running) -> (Pair, Option<Results>) {
    let given = turns::give_all(&running.cell);
    let answer = put_aside(running);
    let Answered { message, handed } = running.cell.answered(answer);
    turns::take_back(running, &given);
    let answer = message.map_or(answer, failure::raised);
    (answer, handed)
}

/// Puts the task aside with all that it has, and gives back what it was woken with.
pub(super) fn put_aside(running: &Running) -> Pair {
    scopes::set_waiting_timers(&running.cell);
    let Some(answer) = fibers::wait(running.scheduler, 0) else {
        failure::panic("a task waited outside of its fiber")
    };
    answer
}
