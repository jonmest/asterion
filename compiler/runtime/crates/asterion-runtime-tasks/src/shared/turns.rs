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
//! The turns that a task has are a list, the last one first, which goes on in the objects of the turns. It begins
//! with the thread while the task is the innermost one there (`last_turn`), and in the cell of the task otherwise.
//! Only the task itself reads and writes it, and what goes with a turn.

use std::collections::VecDeque;
use std::hint;
use std::iter;
use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::{memory, objects};

use super::super::cells::Cell;
use super::super::scheduler::Place;
use super::super::scopes::{self, Reason};
use super::super::{
    Id, Native, Running, World, answer, id_of, innermost, put_aside, registry, running, with,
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
#[derive(Clone)]
struct Waiter {
    /// The task whose clause gets the turn. It is another one than `wakes` if the clause opened a scope
    /// whose body, on the same fiber, waited.
    holder: Id,
    /// The task that goes on with it.
    wakes: Arc<Cell>,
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
    // Nobody has the turn, waits for it, or is inside of it.
    objects::native(asterion_abi::Native::Turn, &[id, 0, 0, 0])
}

/// A clause takes the turn of its `handle`, and waits for it if another clause has it.
pub extern "C" fn ast_turn_take(turn: u64) {
    let task = running::here();
    if task == 0 {
        // Nothing else runs at the same time.
        return;
    }
    if take_free(word(turn, STATE), task) {
        note_here(turn);
    } else {
        take_later(turn);
    }
}

/// The same if the turn is not free: a clause around this one has it, or another task.
#[cold]
#[inline(never)]
fn take_later(turn: u64) {
    let Some(running) = innermost(&|_| true) else {
        return;
    };
    if has(&running.cell, turn) {
        let inner = word(turn, INNER);
        let before = inner.load(Ordering::Relaxed);
        inner.store(before.saturating_add(1), Ordering::Relaxed);
    } else {
        take(&running, turn, running.task);
        note(&running.cell, turn);
    }
}

/// A clause gives the turn of its `handle` back, if it has it.
pub extern "C" fn ast_turn_give(turn: u64) {
    let task = running::here();
    if task != 0 {
        if running::last_turn() == turn && word(turn, INNER).load(Ordering::Relaxed) == 0 {
            running::set_last_turn(word(turn, NEXT).load(Ordering::Relaxed));
            give(turn, task);
        } else if running::look(|running| running.is_some_and(|one| is_over(&one.cell, turn))) {
            give(turn, task);
        }
    }
}

/// Whether the task has the turn and its outermost clause with it ends now, which is noted.
#[cold]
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
    forget(turn);
    true
}

/// Puts a turn that the innermost task on this thread took at the front of its list.
#[inline]
fn note_here(turn: u64) {
    word(turn, NEXT).store(running::last_turn(), Ordering::Relaxed);
    running::set_last_turn(turn);
}

/// The same for a task that waited, maybe on another thread, so nothing of the thread may be known from before. It
/// need not be the innermost one: a simulation or the body of a scope can run on its fiber.
#[inline(never)]
fn note(cell: &Cell, turn: u64) {
    if running::here() == cell.id {
        note_here(turn);
    } else {
        word(turn, NEXT).store(cell.turns.load(Ordering::Relaxed), Ordering::Relaxed);
        cell.turns.store(turn, Ordering::Relaxed);
    }
}

/// Takes a turn that is not the first one out of the list of the innermost task. Clauses end from the inside out, so
/// that is rare.
fn forget(turn: u64) {
    let next = word(turn, NEXT).load(Ordering::Relaxed);
    let mut last = running::last_turn();
    if last == turn {
        running::set_last_turn(next);
        return;
    }
    while last != 0 {
        let place = word(last, NEXT);
        last = place.load(Ordering::Relaxed);
        if last == turn {
            place.store(next, Ordering::Relaxed);
            return;
        }
    }
}

/// Gives back the turns of the clauses whose code runs on the fiber of a task that is about to be put
/// aside, for others to have meanwhile.
pub(crate) fn give_all(cell: &Cell) -> Vec<Given> {
    let mut given = Vec::new();
    if cell.on_fiber_of().is_none() {
        let turn = if running::here() == cell.id {
            let last = running::last_turn();
            if last != 0 {
                running::set_last_turn(0);
            }
            last
        } else {
            let turn = cell.turns.load(Ordering::Relaxed);
            if turn != 0 {
                cell.turns.store(0, Ordering::Relaxed);
            }
            turn
        };
        if turn != 0 {
            give_chain(turn, cell.id, &mut given);
        }
        return given;
    }
    // The list of the innermost task is with the thread, and those of the others are in their cells.
    if running::here() == cell.id {
        let last = running::last_turn();
        if last != 0 {
            cell.turns.store(last, Ordering::Relaxed);
        }
        running::set_last_turn(0);
    }
    for cell in on_one_fiber(cell) {
        let turn = cell.turns.load(Ordering::Relaxed);
        if turn != 0 {
            cell.turns.store(0, Ordering::Relaxed);
        }
        give_chain(turn, cell.id, &mut given);
    }
    given
}

/// Gives back the turns of the list that begins with `turn`.
fn give_chain(mut turn: u64, holder: Id, given: &mut Vec<Given>) {
    while turn != 0 {
        let next = word(turn, NEXT).load(Ordering::Relaxed);
        let place = word(turn, INNER);
        let inner = place.load(Ordering::Relaxed);
        if inner != 0 {
            place.store(0, Ordering::Relaxed);
        }
        given.push(Given {
            turn,
            holder,
            inner,
        });
        give(turn, holder);
        turn = next;
    }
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
        if inner != 0 {
            word(turn, INNER).store(inner, Ordering::Relaxed);
        }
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
    let handed = mem::replace(&mut running.cell.hot().handed, 0);
    let since = Instant::now();
    let mut place = Place::Back;
    while with(|world| {
        let waiter = Waiter {
            holder,
            wakes: Arc::clone(&running.cell),
            since,
        };
        waits(world, turn, waiter, place)
    }) {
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
    scopes::waits_cell(&waiter.wakes, Reason::Turn);
    match place {
        Place::Front => line.waiting.push_front(waiter),
        Place::Back => line.waiting.push_back(waiter),
    }
    true
}

/// Gives a turn of the task `holder` back.
#[inline]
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
    pass_to_next(turn);
}

/// Gives a turn that a task has to one that waits for it.
#[cold]
#[inline(never)]
fn pass_to_next(turn: u64) {
    let id = id_of(turn, Native::Turn);
    with(|world| pass_on(world, id, word(turn, STATE)));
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
        Some((next.wakes, has, line.waiting.is_empty()))
    });
    let Some((wakes, has, is_last)) = next else {
        state.store(0, Ordering::Release);
        return;
    };
    if is_last {
        world.turns.remove(&id);
    }
    let waiters = if is_last { 0 } else { WAITERS };
    state.store(has | waiters, Ordering::Release);
    scopes::wake_cell(world, wakes, answer(0), Results::Numbers, Place::Back);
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
    use super::super::super::scopes::{Code, Reason, State};
    use super::super::super::{Clock, Id, Running, registry, running, with};
    use super::{
        ASKS_AGAIN, HOLDER, PATIENCE, STATE, Waiter, ast_turn_give, ast_turn_new, ast_turn_take,
        give, give_all, take_back, take_free, waits, word,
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
    fn waits_since(turn: u64, task: &Arc<Cell>, since: Instant, place: Place) {
        let waiter = Waiter {
            holder: task.id,
            wakes: Arc::clone(task),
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
    fn a_task_that_waits_again_is_noted_waiting_even_if_another_is_last_in_line() {
        let _alone = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let (turn, tasks) = (ast_turn_new(), [(); 3].map(|()| task()));
        let [first, second, third] = &tasks;
        assert!(take_free(word(turn, STATE), first.id));
        let soon = Instant::now() + Duration::from_secs(3600);
        waits_since(turn, third, soon, Place::Back);
        // The second task was woken to ask again, and waits at the front of the line.
        second.hot().state = State::Running;
        waits_since(turn, second, soon, Place::Front);
        assert!(matches!(second.hot().state, State::Waiting(Reason::Turn)));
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

    fn runs(cell: &Arc<Cell>, clock: Clock) -> Running {
        Running {
            scheduler: 0,
            task: cell.id,
            clock,
            cell: Arc::clone(cell),
        }
    }

    /// The list of a task is with the thread or in its cell, whatever else runs on the thread meanwhile.
    // [EFF-33]
    #[test]
    fn a_task_that_waits_while_a_simulation_runs_on_its_fiber_gives_its_turns_back() {
        let _alone = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let [task, simulated] = [task(), task()];
        let [first, second] = [ast_turn_new(), ast_turn_new()];
        running::enter(runs(&task, Clock::Real));
        ast_turn_take(first);
        ast_turn_take(second);
        running::enter(runs(&simulated, Clock::Simulated));
        // Nothing else runs at the same time as a simulation.
        let other = ast_turn_new();
        ast_turn_take(other);
        assert_eq!([first, second, other].map(holder), [task.id, task.id, 0]);

        let given = give_all(&task);
        assert_eq!(
            given.iter().map(|given| given.turn).collect::<Vec<_>>(),
            [second, first]
        );
        assert_eq!([first, second].map(holder), [0, 0]);

        take_back(&runs(&task, Clock::Real), &given);
        running::leave();
        assert_eq!([first, second].map(holder), [task.id, task.id]);
        ast_turn_give(second);
        ast_turn_give(first);
        assert_eq!([first, second].map(holder), [0, 0]);
        assert_eq!(running::last_turn(), 0);
        running::leave();
    }
}
