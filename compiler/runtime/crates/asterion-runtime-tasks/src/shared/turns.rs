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
//! A turn that is given back is free for whoever asks first, and one task that waits is woken to ask
//! again. If it went to that task directly, every clause would end with a change of tasks once a single
//! one waits, and that takes many times as long as most clauses. No rule promises an order. A task that
//! waits for longer than `PATIENCE` gets the turn directly, so that nobody waits forever.
//!
//! A clause has its turn only while it runs, so whoever finds it taken looks again for a moment before
//! it waits.
//!
//! The turns that a task has are a list, the last one first, which begins in its cell and goes on in
//! the objects of the turns. Only the task itself reads and writes it, and what goes with a turn.

use std::collections::VecDeque;
use std::hint;
use std::iter;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use asterion_abi::{COUNT, Kind, MASK, SHAPE, Shape};
use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::{memory, objects};

use super::super::cells::Cell;
use super::super::scheduler::Place;
use super::super::scopes::{self, Reason};
use super::super::{
    Clock, Id, Native, Running, World, answer, id_of, innermost, put_aside, registry, running, with,
};

/// The bit of the state that says that tasks wait for the turn.
const WAITERS: u64 = 1 << 63;

/// The bit of the state that says that a task was woken to ask for the turn again, and did not yet. No other one is
/// woken meanwhile.
const ASKS_AGAIN: u64 = 1 << 62;

/// The part of the state that is the number of the task that has the turn.
const HOLDER: u64 = !(WAITERS | ASKS_AGAIN);

/// How long a task waits for a turn that others get before it.
const PATIENCE: Duration = Duration::from_millis(1);

/// How often a task looks whether a turn is free before it waits. That is about a microsecond.
const LOOKS: u32 = 30;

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
    /// When a task that waited for long got the turn directly, last.
    went_directly: Option<Instant>,
}

/// A task that waits for a turn.
#[derive(Clone, Copy)]
struct Waiter {
    /// The task whose clause gets the turn. It is another one than `task` if the clause opened a scope
    /// whose body, on the same fiber, waited.
    holder: Id,
    /// The task that goes on with it.
    task: Id,
    since: Instant,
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
    let is_done = running::look(|running| {
        running
            .filter(|running| running.clock == Clock::Real)
            .is_none_or(|running| take_at_once(&running.cell, turn))
    });
    if is_done {
        return;
    }
    let Some(running) = innermost(&|_| true) else {
        return;
    };
    take(&running, turn, running.task);
    note(&running.cell, turn);
}

/// Takes the turn for a clause of the task if it is free, or if a clause around this one has it.
fn take_at_once(cell: &Cell, turn: u64) -> bool {
    if take_free(word(turn, STATE), cell.id) {
        note(cell, turn);
        return true;
    }
    let is_inner = has(cell, turn);
    if is_inner {
        let inner = word(turn, INNER);
        let before = inner.load(Ordering::Relaxed);
        inner.store(before.saturating_add(1), Ordering::Relaxed);
    }
    is_inner
}

/// A clause gives the turn of its `handle` back, if it has it.
pub extern "C" fn ast_turn_give(turn: u64) {
    let holder = running::look(|running| {
        let running = running.filter(|running| running.clock == Clock::Real)?;
        is_over(&running.cell, turn).then_some(running.task)
    });
    if let Some(holder) = holder {
        give(turn, holder);
    }
}

/// Whether the task has the turn and its outermost clause with it ends now, which is noted.
fn is_over(cell: &Cell, turn: u64) -> bool {
    if !has(cell, turn) {
        return false;
    }
    let inner = word(turn, INNER);
    let more = inner.load(Ordering::Relaxed);
    if more > 0 {
        inner.store(more.saturating_sub(1), Ordering::Relaxed);
        return false;
    }
    forget(cell, turn);
    true
}

/// Puts a turn that the task took at the front of its list.
fn note(cell: &Cell, turn: u64) {
    word(turn, NEXT).store(cell.turns.load(Ordering::Relaxed), Ordering::Relaxed);
    cell.turns.store(turn, Ordering::Relaxed);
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

/// Takes the turn if no task has it, also if some wait for it.
fn take_free(state: &AtomicU64, holder: Id) -> bool {
    let mut seen = state.load(Ordering::Relaxed);
    while seen & HOLDER == 0 {
        match state.compare_exchange_weak(seen, seen | holder, Ordering::Acquire, Ordering::Relaxed)
        {
            Ok(_) => return true,
            Err(now) => seen = now,
        }
    }
    false
}

/// The same, and looks again for a moment.
fn take_soon(state: &AtomicU64, holder: Id) -> bool {
    for _ in 0..LOOKS {
        if take_free(state, holder) {
            return true;
        }
        hint::spin_loop();
    }
    false
}

/// Takes a turn for the task `holder`, a clause of which runs on the fiber of `running`, which waits for
/// it if need be.
fn take(running: &Running, turn: u64, holder: Id) {
    let state = word(turn, STATE);
    if take_soon(state, holder) {
        return;
    }
    // A value that a channel handed to the task is not for one that waits for a turn: a cancel would
    // give it back to the channel.
    let handed = running.cell.hot().handed.take();
    let waiter = Waiter {
        holder,
        task: running.task,
        since: Instant::now(),
    };
    let mut place = Place::Back;
    while with(|world| waits(world, turn, waiter, place)) {
        // The answer is a stop signal if the task was cancelled since then. It stops at its next operation
        // of `Async` in any case, and not in the middle of a clause that did not begin to wait.
        put_aside(running);
        // It was handed over, or it is free, or another task was faster.
        if state.load(Ordering::Acquire) & HOLDER == holder {
            break;
        }
        state.fetch_and(!ASKS_AGAIN, Ordering::Relaxed);
        if take_soon(state, holder) {
            break;
        }
        place = Place::Front;
    }
    running.cell.hot().handed = handed;
    // A task that panicked did not take back what it noted here.
    word(turn, INNER).store(0, Ordering::Relaxed);
}

/// Notes that a task waits for a turn, unless it is free by now: then the task has it, and does not wait.
fn waits(world: &mut World, turn: u64, waiter: Waiter, place: Place) -> bool {
    if !join(word(turn, STATE), waiter.holder) {
        return false;
    }
    let line = world.turns.entry(id_of(turn, Native::Turn));
    let line = line.or_insert_with(|| Line {
        turn,
        waiting: VecDeque::new(),
        went_directly: None,
    });
    match place {
        Place::Front => line.waiting.push_front(waiter),
        Place::Back => line.waiting.push_back(waiter),
    }
    scopes::waits(waiter.task, Reason::Turn);
    true
}

/// Gives a turn of the task `holder` back.
fn give(turn: u64, holder: Id) {
    let state = word(turn, STATE);
    let mut seen = holder;
    // While a task that was woken did not ask again, the turn is free for it and for all others.
    while seen == holder || seen & ASKS_AGAIN != 0 {
        match state.compare_exchange_weak(
            seen,
            seen & !HOLDER,
            Ordering::Release,
            Ordering::Relaxed,
        ) {
            Ok(_) => return,
            Err(now) => seen = now,
        }
    }
    let id = id_of(turn, Native::Turn);
    with(|world| pass_on(world, id, state));
}

/// Whether a clause whose code runs on the fiber of the task has the turn.
fn has(cell: &Cell, turn: u64) -> bool {
    let holder = word(turn, STATE).load(Ordering::Relaxed) & HOLDER;
    holder != 0 && on_one_fiber(cell).any(|cell| cell.id == holder)
}

/// The task, the one that opened its scope if it is the body of one on the same fiber, and so on
/// outward.
fn on_one_fiber(cell: &Cell) -> impl Iterator<Item = &Cell> {
    iter::successors(Some(cell), |cell| cell.on_fiber_of())
}

/// Gives a turn that a task has back, for the first task that waits for it: directly if that waited for long, and
/// otherwise by waking it, so that it asks again. It goes directly at most once in `PATIENCE`: if many tasks wait for
/// long, each clause would end with a change of tasks otherwise.
fn pass_on(world: &mut World, id: Id, state: &AtomicU64) {
    let next = world.turns.get_mut(&id).and_then(|line| {
        let next = line.waiting.pop_front()?;
        let is_late = |since: Instant| since.elapsed() >= PATIENCE;
        let gets_it = is_late(next.since) && line.went_directly.is_none_or(is_late);
        if gets_it {
            line.went_directly = Some(Instant::now());
        }
        let has = if gets_it { next.holder } else { ASKS_AGAIN };
        Some((next.task, has, line.waiting.is_empty()))
    });
    let Some((task, has, is_last)) = next else {
        state.store(0, Ordering::Release);
        return;
    };
    if is_last {
        world.turns.remove(&id);
    }
    let waiters = if is_last { 0 } else { WAITERS };
    state.store(has | waiters, Ordering::Release);
    scopes::wake(world, task, answer(0), Results::Numbers, Place::Back);
}

/// Gives the turns of a task that panicked to the tasks that wait for them, because its clauses
/// never give them back. A turn that no task waits for yet is taken by the next one (`join`).
pub(crate) fn pass_all_on(world: &mut World, holder: Id) {
    let held: Vec<(Id, u64)> = world
        .turns
        .iter()
        .filter(|(_, line)| word(line.turn, STATE).load(Ordering::Relaxed) & HOLDER == holder)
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
        let has_it = seen & HOLDER;
        let (wanted, waits) = if has_it == 0 || !scopes::is_alive(has_it) {
            (seen & !HOLDER | holder, false)
        } else {
            (seen | WAITERS, true)
        };
        match state.compare_exchange(seen, wanted, Ordering::Acquire, Ordering::Acquire) {
            Ok(_) => return waits,
            Err(now) => seen = now,
        }
    }
}

/// A field of the object of a turn, which the clauses that have the turn or wait for it keep alive.
fn word<'turn>(turn: u64, field: u32) -> &'turn AtomicU64 {
    memory::atomic_word(turn, objects::field_offset(field))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;

    use super::super::super::cells::{Cell, Counts, NewTask, Origin};
    use super::super::super::scheduler::Place;
    use super::super::super::scopes::{Code, State};
    use super::super::super::{Clock, Id, registry, with};
    use super::{
        ASKS_AGAIN, HOLDER, PATIENCE, STATE, Waiter, ast_turn_new, give, take_free, waits, word,
    };

    /// A task that nobody runs: what happens to it is only noted.
    fn task() -> Arc<Cell> {
        let origin = Origin {
            scheduler: 0,
            clock: Clock::Simulated,
            counts: Arc::new(Counts::new(Frame::here())),
        };
        let new = NewTask {
            scope: None,
            number: 0,
            code: Code::Started,
            results: Results::Numbers,
            caught: Caught::No,
            held: false,
        };
        let task = Cell::new(registry::next(), &origin, new);
        task.hot().state = State::Running;
        registry::add_task(&task);
        task
    }

    /// Lets a task that has waited since `since` wait for the turn.
    fn waits_since(turn: u64, task: &Cell, since: Instant, place: Place) {
        let waiter = Waiter {
            holder: task.id,
            task: task.id,
            since,
        };
        assert!(with(|world| waits(world, turn, waiter, place)));
    }

    fn holder(turn: u64) -> Id {
        word(turn, STATE).load(Ordering::Relaxed) & HOLDER
    }

    fn is_woken(task: &Cell) -> bool {
        matches!(task.hot().state, State::Ready)
    }

    /// The table is one for all tests. The objects of turns stay: only the start program can free one.
    static ONE: Mutex<()> = Mutex::new(());

    // [EFF-33]
    #[test]
    fn a_turn_that_is_given_back_is_free_for_whoever_asks_and_one_task_is_woken() {
        let _alone = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let (turn, tasks) = (ast_turn_new(), [(); 4].map(|()| task()));
        let [first, second, third, other] = &tasks;
        let state = word(turn, STATE);
        assert!(take_free(state, first.id));
        // They begin to wait in an hour, so that nobody waits for long, however slowly this runs.
        let soon = Instant::now() + Duration::from_secs(3600);
        waits_since(turn, second, soon, Place::Back);
        waits_since(turn, third, soon, Place::Back);
        give(turn, first.id);
        assert_eq!((holder(turn), is_woken(second)), (0, true));
        // As long as the woken one did not ask, others take the turn again and again, and wake nobody else.
        for _ in 0..3 {
            assert!(take_free(state, other.id));
            give(turn, other.id);
        }
        assert!(!is_woken(third));
        // It asks, and the next one who gives the turn back wakes the last one.
        state.fetch_and(!ASKS_AGAIN, Ordering::Relaxed);
        assert!(take_free(state, second.id));
        give(turn, second.id);
        assert_eq!((holder(turn), is_woken(third)), (0, true));
    }

    // [EFF-33]
    #[test]
    fn a_task_that_waited_for_long_gets_the_turn_directly_but_not_every_one_after_it() {
        let _alone = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let (turn, tasks) = (ast_turn_new(), [(); 3].map(|()| task()));
        let [first, second, third] = &tasks;
        let long_ago = Instant::now().checked_sub(PATIENCE * 2).unwrap();
        assert!(take_free(word(turn, STATE), first.id));
        for late in [second, third] {
            waits_since(turn, late, long_ago, Place::Back);
        }
        waits_since(turn, &task(), Instant::now(), Place::Back);
        give(turn, first.id);
        assert_eq!((holder(turn), is_woken(second)), (second.id, true));
        // The next handover within a moment would make each clause end with a change of tasks.
        let before = Instant::now();
        give(turn, second.id);
        if before.elapsed() < PATIENCE / 2 {
            assert_eq!((holder(turn), is_woken(third)), (0, true));
        }
    }
}
