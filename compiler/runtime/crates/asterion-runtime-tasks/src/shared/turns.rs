//! The turn of a handler whose clauses tasks share (EFF-33): while a clause has it, no other clause
//! of the same `handle` runs. A clause gives it back when it calls `resume`, when it ends, and
//! around code that can wait, so it never holds the turn while it waits.
//!
//! Only tasks of `main` take turns, because only they run at the same time. In a simulation and
//! outside of tasks, one piece of code runs at a time anyway, as on JavaScript, so the turn costs
//! nothing there and changes no order.
//!
//! The object of a turn has its state in a word that tasks change atomically: 0 while no task has
//! it, or the number of the task that has it, with the highest bit set while others wait. Taking a
//! free turn and giving one back that no task waits for need no lock; the tasks that wait are in
//! the table of tasks.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

use asterion_abi::{COUNT, Kind, MASK, SHAPE, Shape};
use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::{memory, objects};

use super::super::scheduler::Place;
use super::super::scopes::{self, Reason};
use super::super::{Clock, Id, Native, Running, answer, id_of, innermost, registry, suspend, with};

/// The bit of the state that says that tasks wait for the turn.
const WAITERS: u64 = 1 << 63;

/// A new turn, for a `handle` whose clauses tasks may run at the same time (EFF-33).
#[must_use]
pub extern "C" fn ast_turn_new() -> u64 {
    let id = registry::next();
    let object = objects::allocate(48);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 3,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), Native::Turn.code());
    memory::write(object, objects::field_offset(1), id);
    memory::write(object, objects::field_offset(2), 0);
    object
}

/// A clause takes the turn of its `handle`, and waits for it if another clause has it.
pub extern "C" fn ast_turn_take(turn: u64) {
    let Some(running) = task_of_main() else {
        return;
    };
    let state = state_of(turn);
    let me = running.task;
    if state
        .compare_exchange(0, me, Ordering::Acquire, Ordering::Relaxed)
        .is_ok()
    {
        return;
    }
    let id = id_of(turn, Native::Turn);
    if with(|world| {
        let waits = join(state, me);
        if waits {
            world.turns.entry(id).or_default().push_back(me);
            scopes::waits(me, Reason::Turn);
        }
        waits
    }) {
        // The task that gives the turn back hands it to this one.
        suspend(&running);
    }
}

/// A clause gives the turn of its `handle` back, if it has it.
pub extern "C" fn ast_turn_give(turn: u64) {
    let Some(running) = task_of_main() else {
        return;
    };
    let state = state_of(turn);
    let me = running.task;
    if state
        .compare_exchange(me, 0, Ordering::Release, Ordering::Relaxed)
        .is_ok()
        || state.load(Ordering::Relaxed) != me | WAITERS
    {
        return;
    }
    let id = id_of(turn, Native::Turn);
    with(|world| {
        let waiting = world.turns.get_mut(&id);
        let Some(next) = waiting.and_then(VecDeque::pop_front) else {
            state.store(0, Ordering::Release);
            return;
        };
        let more = world
            .turns
            .get(&id)
            .is_some_and(|waiting| !waiting.is_empty());
        if !more {
            world.turns.remove(&id);
        }
        let waiters = if more { WAITERS } else { 0 };
        state.store(next | waiters, Ordering::Release);
        scopes::wake(world, next, answer(0), Results::Numbers, Place::Back);
    });
}

/// Takes the turn for the task `me` if it is free, or notes that a task waits for it. Gives back
/// whether `me` waits. Only runs while the table is locked, as does every change of the bit of
/// waiters.
fn join(state: &AtomicU64, me: Id) -> bool {
    let mut seen = state.load(Ordering::Acquire);
    loop {
        if seen & !WAITERS == me {
            return false;
        }
        let (wanted, waits) = if seen == 0 {
            (me, false)
        } else {
            (seen | WAITERS, true)
        };
        match state.compare_exchange(seen, wanted, Ordering::Acquire, Ordering::Acquire) {
            Ok(_) => return waits,
            Err(now) => seen = now,
        }
    }
}

/// The task of `main` that runs on this thread, if the innermost task is one.
fn task_of_main() -> Option<Running> {
    innermost(&|_| true).filter(|running| running.clock == Clock::Real)
}

/// The word of the state of a turn.
fn state_of<'turn>(turn: u64) -> &'turn AtomicU64 {
    memory::atomic_word(turn, objects::field_offset(2))
}
