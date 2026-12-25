//! The threads of Tokio, one for each processor core, which run the tasks of `main` that are ready,
//! and wait for their timers.

use std::cell::Cell as StdCell;
use std::mem;
use std::panic;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use asterion_runtime_fibers::fibers::{self, Step};
use asterion_runtime_fibers::{stack, threads};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use tokio::runtime::{Builder, Runtime};
use tokio::time;

use super::super::cells::{Cell, Hot, Thread};
use super::super::scopes::{self, Code, State};
use super::super::{After, Running, answer, enter, leave, with};
use super::run::check_end;
use super::timers::{fire, rearm, time};

/// The runtime of Tokio, with a thread for each processor core, or as many as
/// `TOKIO_WORKER_THREADS` says.
/// Input and output run on it as well (`system/reactor.rs`).
pub fn tokio() -> &'static Runtime {
    static TOKIO: OnceLock<Runtime> = OnceLock::new();
    TOKIO.get_or_init(|| {
        // Tokio panics if the system refuses a thread, and has no other way to say so.
        let hook = panic::take_hook();
        panic::set_hook(Box::new(|_| {
            failure::panic("the system gives the program no more threads, and its tasks need them")
        }));
        let built = Builder::new_multi_thread()
            .enable_time()
            .enable_io()
            .on_thread_start(|| {
                stack::guard_fibers_of_this_thread();
                threads::enter();
            })
            .on_thread_park(|| {
                if !HAS_PARKED.replace(true) {
                    PARKED_ONCE.fetch_add(1, Ordering::Relaxed);
                }
                PARKED.fetch_add(1, Ordering::Relaxed);
            })
            .on_thread_unpark(|| {
                PARKED.fetch_sub(1, Ordering::Relaxed);
            })
            .on_thread_stop(threads::leave)
            .build();
        panic::set_hook(hook);
        built.unwrap_or_else(|problem| {
            failure::panic(&format!("the threads for tasks could not start: {problem}"))
        })
    })
}

/// How many tasks a thread of Tokio runs one after the other from `NEXT`, before it gives the next
/// one to the queue of Tokio, so that the work of Tokio and its other tasks get their turn.
const MOST_IN_A_ROW: u32 = 3;

thread_local! {
    /// Whether this thread runs a task of `main` (`run_on_thread`).
    static RUNS: StdCell<bool> = const { StdCell::new(false) };
    /// A task that a task on this thread made ready, which this thread runs once that task waits or
    /// ended, without a turn through the queue of Tokio, as Tokio does with the task that a task
    /// woke last. A task that waits for another often wakes it and then waits.
    static NEXT: StdCell<Option<Arc<Cell>>> = const { StdCell::new(None) };
    /// Whether this thread has had nothing to do before.
    static HAS_PARKED: StdCell<bool> = const { StdCell::new(false) };
}

/// How many threads of Tokio have nothing to do now, and how many had so before: the others are
/// new, and look for something.
static PARKED: AtomicUsize = AtomicUsize::new(0);
static PARKED_ONCE: AtomicUsize = AtomicUsize::new(0);

/// Whether a thread of Tokio is free for another task.
fn one_is_free() -> bool {
    PARKED.load(Ordering::Relaxed) > 0
        || PARKED_ONCE.load(Ordering::Relaxed) < tokio().metrics().num_workers()
}

/// Hands a task of `main` that is ready to a thread that has nothing to do, if there is one, and
/// otherwise to this thread, if it runs a task and has none to run next, or to the queue of Tokio.
pub(crate) fn spawn(cell: Arc<Cell>) {
    if one_is_free() {
        to_tokio(cell);
        // Tokio keeps the task that a thread started last for this thread, and no other one can
        // take it from there. So this takes its place, and the task goes to where others look. It
        // also wakes a thread, which matters when no task runs here: this thread then waited for
        // connections and timers, and if it calculated now, nobody would wait for them.
        drop(tokio().spawn(async {}));
        return;
    }
    let kept = RUNS.get().then(|| NEXT.replace(Some(Arc::clone(&cell))));
    match kept {
        Some(None) => {}
        // Another task was here first, and stays: this one goes to the queue of Tokio.
        Some(Some(first)) => {
            NEXT.set(Some(first));
            to_tokio(cell);
        }
        None => to_tokio(cell),
    }
}

/// Hands a task of `main` that is ready to the queue of Tokio.
fn to_tokio(cell: Arc<Cell>) {
    tokio().spawn(async move { run_on_thread(&cell) });
}

/// Does what the table put aside for the time after its lock.
pub(crate) fn after(action: After) {
    match action {
        After::Timer {
            scheduler,
            key,
            micros,
            mut waiting,
        } => {
            tokio().spawn(async move {
                let time_is_up = time::timeout(Duration::from_micros(micros), waiting.changed());
                if time_is_up.await.is_ok() {
                    return;
                }
                with(|world| {
                    let now = time(world, scheduler).max(key.due);
                    fire(world, scheduler, now);
                    rearm(world, scheduler, key);
                    check_end(world, scheduler);
                });
            });
        }
        After::Done(sender, finish) => {
            sender.send(finish).ok();
        }
    }
}

/// Runs a task of `main` on the thread of Tokio that this is, and then the tasks that it handed
/// this thread (`NEXT`). A task that was woken while it ran goes back into the queue; when the last
/// task that runs stops, the scheduler may have ended.
fn run_on_thread(cell: &Arc<Cell>) {
    RUNS.set(true);
    let mut cell = Arc::clone(cell);
    let mut in_a_row = 0;
    loop {
        run_one(&cell);
        let Some(next) = NEXT.take() else {
            break;
        };
        in_a_row += 1;
        if in_a_row > MOST_IN_A_ROW {
            to_tokio(next);
            break;
        }
        cell = next;
    }
    RUNS.set(false);
}

/// Runs a task of `main` until it waits or ended.
fn run_one(cell: &Arc<Cell>) {
    let cell = &step(cell);
    let again = {
        let mut hot = cell.hot();
        let again = matches!(hot.state, State::Ready);
        hot.thread = if again { Thread::Queued } else { Thread::Off };
        again
    };
    if again {
        to_tokio(Arc::clone(cell));
        return;
    }
    if cell.counts.busy.fetch_sub(1, Ordering::AcqRel) == 1 {
        with(|world| check_end(world, cell.scheduler));
    }
}

/// Runs a task that is ready until it ends or waits. A wait for a scheduler further out puts this
/// one aside as a whole. Gives back the task whose code the fiber ran last: the body of a scope
/// that runs on the fiber of the task that opened it, or that task again once the body ended.
pub(super) fn step(cell: &Arc<Cell>) -> Arc<Cell> {
    let Some((fiber, answer)) = start(cell) else {
        return Arc::clone(cell);
    };
    let mut running = Running {
        scheduler: cell.scheduler,
        task: cell.id,
        clock: cell.clock,
        cell: Arc::clone(cell),
    };
    let mut answer = answer;
    loop {
        enter(running);
        let stepped = fibers::step(fiber, answer);
        running = leave().unwrap_or_else(|| failure::panic("a task stopped that did not run"));
        match stepped {
            Step::Ended(ended) => {
                scopes::ended(&running.cell, ended);
                fibers::free(fiber);
                return running.cell;
            }
            Step::Waits(target) if target == running.scheduler => return running.cell,
            Step::Panicked => {
                scopes::left_by_panic(&running.cell);
                return running.cell;
            }
            Step::Waits(target) => {
                answer = fibers::wait(target, fiber).unwrap_or_else(|| {
                    failure::panic(
                        "code inside `async.simulate` waited on a task or handler from outside",
                    )
                });
            }
        }
    }
}

/// Marks a task that is ready as running, and gives back its fiber and its answer. A task that
/// starts takes its code under its lock, so that a cancel finds it either ready or running.
fn start(cell: &Cell) -> Option<(u64, Pair)> {
    let (code, answer) = {
        let mut hot = cell.hot();
        if !matches!(hot.state, State::Ready) {
            return None;
        }
        if hot.fiber != 0 {
            return Some((hot.fiber, running(&mut hot)));
        }
        let code: Box<dyn FnOnce() -> Pair + Send> =
            match mem::replace(&mut hot.code, Code::Started) {
                Code::Rust(code) => code,
                Code::Closure(closure) => Box::new(move || closure.call()),
                Code::Started | Code::Ended => return None,
            };
        (code, running(&mut hot))
    };
    let fiber = fibers::task(code, cell.caught, cell.opener());
    cell.hot().fiber = fiber;
    Some((fiber, answer))
}

/// Marks a task as running on this thread, and takes its answer.
fn running(hot: &mut Hot) -> Pair {
    hot.state = State::Running;
    hot.thread = Thread::On;
    mem::replace(&mut hot.answer, answer(0))
}
