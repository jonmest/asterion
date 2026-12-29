//! The turn of a handler whose clauses tasks share (EFF-33): while a clause has it, no other clause
//! of the same `handle` runs. A clause gives it back when it calls `resume` and when it ends. While
//! its task is put aside, whatever it waits for, others have the turn (`give_all`), and the task
//! takes it again before its code goes on (`take_back`). So a clause never holds the turn while it
//! waits, and what it calls never runs without it: a function that a clause calls may change the same
//! variables as the clause, and no type says so.
//!
//! Only tasks of `main` take turns, because only they run at the same time. In a simulation and
//! outside of tasks, one piece of code runs at a time anyway, as on JavaScript, so the turn costs
//! nothing there and changes no order.
//!
//! The object of a turn has its state in a word that tasks change atomically: 0 while no task has
//! it, or the number of the task that has it, with the highest bit set while others wait. Taking a
//! free turn and giving one back that no task waits for need no lock; the tasks that wait are in
//! the table of tasks.
//!
//! The turns that a task has are a list, the last one first, which begins in its cell and goes on in
//! the objects of the turns. Only the task itself reads and writes it, and what goes with a turn.

use std::collections::VecDeque;
use std::iter;
use std::sync::atomic::{AtomicU64, Ordering};

use asterion_abi::{COUNT, Kind, MASK, SHAPE, Shape};
use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::{memory, objects};

use super::super::cells::Cell;
use super::super::scheduler::Place;
use super::super::scopes::{self, Reason};
use super::super::{
    Clock, Id, Native, Running, World, answer, id_of, innermost, put_aside, registry, with,
};

/// The bit of the state that says that tasks wait for the turn.
const WAITERS: u64 = 1 << 63;

/// The fields of the object of a turn, after what it is and its number: its state, the turn that its task
/// took before it, and the `inner` of `Given`.
const STATE: u32 = 2;
const NEXT: u32 = 3;
const INNER: u32 = 4;

/// The tasks that wait for a turn.
pub(crate) struct Line {
    /// The object of the turn, which the clauses that wait keep alive.
    turn: u64,
    waiting: VecDeque<Waiter>,
}

/// A task that waits for a turn.
#[derive(Clone, Copy)]
struct Waiter {
    /// The task whose clause gets the turn. It is another one than `task` if the clause opened a scope
    /// whose body, on the same fiber, waited.
    holder: Id,
    /// The task that goes on with it.
    task: Id,
}

/// A turn that was given back while a task waits.
#[derive(Clone, Copy)]
pub(crate) struct Given {
    turn: u64,
    holder: Id,
    /// How many clauses inside of the one that has the turn are of the same `handle`. They give nothing
    /// back when they end.
    inner: u64,
}

/// A new turn, for a `handle` whose clauses tasks may run at the same time (EFF-33).
#[must_use]
pub extern "C" fn ast_turn_new() -> u64 {
    let id = registry::next();
    let object = objects::allocate(64);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 5,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), Native::Turn.code());
    memory::write(object, objects::field_offset(1), id);
    for field in [STATE, NEXT, INNER] {
        memory::write(object, objects::field_offset(field), 0);
    }
    object
}

/// A clause takes the turn of its `handle`, and waits for it if another clause has it.
pub extern "C" fn ast_turn_take(turn: u64) {
    let Some(running) = task_of_main() else {
        return;
    };
    let holder = running.task;
    let is_free = word(turn, STATE)
        .compare_exchange(0, holder, Ordering::Acquire, Ordering::Relaxed)
        .is_ok();
    if !is_free {
        if has(&running.cell, turn) {
            word(turn, INNER).fetch_add(1, Ordering::Relaxed);
            return;
        }
        take(&running, turn, holder);
    }
    note(&running.cell, turn);
}

/// A clause gives the turn of its `handle` back, if it has it.
pub extern "C" fn ast_turn_give(turn: u64) {
    let Some(running) = task_of_main() else {
        return;
    };
    if !has(&running.cell, turn) {
        return;
    }
    let inner = word(turn, INNER);
    match inner.load(Ordering::Relaxed) {
        0 => {
            forget(&running.cell, turn);
            give(turn, running.task);
        }
        more => inner.store(more.saturating_sub(1), Ordering::Relaxed),
    }
}

/// Puts a turn that the task took at the front of its list.
fn note(cell: &Cell, turn: u64) {
    let before = cell.turns.swap(turn, Ordering::Relaxed);
    word(turn, NEXT).store(before, Ordering::Relaxed);
}

/// Takes a turn out of the list of the task. It is the first one, because clauses end from the inside out.
fn forget(cell: &Cell, turn: u64) {
    let next = word(turn, NEXT).load(Ordering::Relaxed);
    let mut place = &cell.turns;
    while place.load(Ordering::Relaxed) != turn {
        match place.load(Ordering::Relaxed) {
            0 => return,
            other => place = word(other, NEXT),
        }
    }
    place.store(next, Ordering::Relaxed);
}

/// Gives back the turns of the clauses whose code runs on the fiber of a task that is about to be put
/// aside, for others to have meanwhile.
pub(crate) fn give_all(cell: &Cell) -> Vec<Given> {
    let mut given = Vec::new();
    for cell in on_one_fiber(cell) {
        let mut turn = cell.turns.swap(0, Ordering::Relaxed);
        while turn != 0 {
            let next = word(turn, NEXT).load(Ordering::Relaxed);
            let inner = word(turn, INNER).swap(0, Ordering::Relaxed);
            let holder = cell.id;
            given.push(Given {
                turn,
                holder,
                inner,
            });
            give(turn, holder);
            turn = next;
        }
    }
    given
}

/// Takes the turns again that `give_all` gave back, in the order in which the clauses took them.
pub(crate) fn take_back(running: &Running, given: &[Given]) {
    for Given {
        turn,
        holder,
        inner,
    } in given.iter().rev().copied()
    {
        take(running, turn, holder);
        word(turn, INNER).store(inner, Ordering::Relaxed);
        let cell = on_one_fiber(&running.cell).find(|cell| cell.id == holder);
        note(cell.unwrap_or(&running.cell), turn);
    }
}

/// Takes a turn for the task `holder`, a clause of which runs on the fiber of `running`, which waits for
/// it if need be.
fn take(running: &Running, turn: u64, holder: Id) {
    let state = word(turn, STATE);
    if state
        .compare_exchange(0, holder, Ordering::Acquire, Ordering::Relaxed)
        .is_ok()
    {
        return;
    }
    // A value that a channel handed to the task is not for one that waits for a turn: a cancel would
    // give it back to the channel.
    let handed = running.cell.hot().handed.take();
    let id = id_of(turn, Native::Turn);
    let waits = with(|world| {
        let waits = join(state, holder);
        if waits {
            let line = world.turns.entry(id).or_insert_with(|| Line {
                turn,
                waiting: VecDeque::new(),
            });
            let task = running.task;
            line.waiting.push_back(Waiter { holder, task });
            scopes::waits(task, Reason::Turn);
        }
        waits
    });
    if waits {
        // The task that gives the turn back hands it to this one. The answer is a stop signal if the
        // task was cancelled since then. It stops at its next operation of `Async` in any case, and
        // not in the middle of a clause that did not begin to wait.
        put_aside(running);
    }
    running.cell.hot().handed = handed;
    // A task that panicked did not take back what it noted here.
    word(turn, INNER).store(0, Ordering::Relaxed);
}

/// Gives a turn of the task `holder` back.
fn give(turn: u64, holder: Id) {
    let state = word(turn, STATE);
    if state
        .compare_exchange(holder, 0, Ordering::Release, Ordering::Relaxed)
        .is_err()
    {
        let id = id_of(turn, Native::Turn);
        with(|world| pass_on(world, id, state));
    }
}

/// Whether a clause whose code runs on the fiber of the task has the turn.
fn has(cell: &Cell, turn: u64) -> bool {
    let holder = word(turn, STATE).load(Ordering::Relaxed) & !WAITERS;
    holder != 0 && on_one_fiber(cell).any(|cell| cell.id == holder)
}

/// The task, the one that opened its scope if it is the body of one on the same fiber, and so on
/// outward.
fn on_one_fiber(cell: &Cell) -> impl Iterator<Item = &Cell> {
    iter::successors(Some(cell), |cell| cell.on_fiber_of())
}

/// Gives a turn to the first task that waits for it.
fn pass_on(world: &mut World, id: Id, state: &AtomicU64) {
    let next = world.turns.get_mut(&id).and_then(|line| {
        let next = line.waiting.pop_front()?;
        Some((next, !line.waiting.is_empty()))
    });
    let Some((next, more)) = next else {
        state.store(0, Ordering::Release);
        return;
    };
    if !more {
        world.turns.remove(&id);
    }
    let waiters = if more { WAITERS } else { 0 };
    state.store(next.holder | waiters, Ordering::Release);
    scopes::wake(world, next.task, answer(0), Results::Numbers, Place::Back);
}

/// Gives the turns of a task that panicked to the tasks that wait for them, because its clauses
/// never give them back. A turn that no task waits for yet is taken by the next one (`join`).
pub(crate) fn pass_all_on(world: &mut World, holder: Id) {
    let held: Vec<(Id, u64)> = world
        .turns
        .iter()
        .filter(|(_, line)| word(line.turn, STATE).load(Ordering::Relaxed) & !WAITERS == holder)
        .map(|(id, line)| (*id, line.turn))
        .collect();
    for (id, turn) in held {
        pass_on(world, id, word(turn, STATE));
    }
}

/// Takes the turn for a clause of the task `holder` if it is free or its task panicked, or notes that a
/// task waits for it. Gives back whether one has to. Only runs while the table is locked, as does every
/// change of the bit of waiters.
fn join(state: &AtomicU64, holder: Id) -> bool {
    let mut seen = state.load(Ordering::Acquire);
    loop {
        let (wanted, waits) = if seen == 0 || !scopes::is_alive(seen & !WAITERS) {
            (holder, false)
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

/// A field of the object of a turn, which the clauses that have the turn or wait for it keep alive.
fn word<'turn>(turn: u64, field: u32) -> &'turn AtomicU64 {
    memory::atomic_word(turn, objects::field_offset(field))
}
