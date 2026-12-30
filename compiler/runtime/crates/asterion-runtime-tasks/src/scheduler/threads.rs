//! The threads of Tokio, one for each processor core, which run the tasks of `main` that are ready,
//! and wait for their timers.

use std::cell::Cell as StdCell;
use std::mem;
use std::panic;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
use super::kept_back::{self, Place};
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
                PARKED.fetch_add(1, Ordering::SeqCst);
                look_after_kept();
            })
            .on_thread_unpark(|| {
                PARKED.fetch_sub(1, Ordering::SeqCst);
            })
            .on_thread_stop(threads::leave)
            .build();
        panic::set_hook(hook);
        built.unwrap_or_else(|problem| {
            failure::panic(&format!("the threads for tasks could not start: {problem}"))
        })
    })
}

thread_local! {
    /// Whether this thread runs a task of `main` (`run_on_thread`).
    static RUNS: StdCell<bool> = const { StdCell::new(false) };
    /// Whether this thread has had nothing to do before.
    static HAS_PARKED: StdCell<bool> = const { StdCell::new(false) };
}

/// How many threads of Tokio have nothing to do now, and how many had so before: the others are
/// new, and look for something.
static PARKED: AtomicUsize = AtomicUsize::new(0);
static PARKED_ONCE: AtomicUsize = AtomicUsize::new(0);

/// Whether a thread of Tokio is free for another task.
fn one_is_free() -> bool {
    PARKED.load(Ordering::SeqCst) > 0
        || PARKED_ONCE.load(Ordering::Relaxed) < tokio().metrics().num_workers()
}

/// The place for the task that this thread runs next, if it runs one now.
fn own_place() -> Option<&'static Place> {
    RUNS.get().then(kept_back::of_this_thread).flatten()
}

/// Hands a task of `main` that is ready to a thread that has nothing to do, if there is one. Otherwise,
/// this thread keeps it back, if it runs a task and has none to run next, and runs it once that task
/// waits or ended, as Tokio does with the task that a task woke last: a task that waits for another often
/// wakes it and then waits.
pub(crate) fn spawn(cell: Arc<Cell>) {
    if one_is_free() {
        to_others(cell);
        return;
    }
    let Some(place) = own_place() else {
        to_tokio(cell);
        return;
    };
    match place.put(cell) {
        // A thread that became free just now did not see the task.
        Ok(()) if one_is_free() => {
            look_after_kept();
            free_the_slot();
        }
        Ok(()) => {}
        // Another task was here first, and stays.
        Err(cell) => to_others(cell),
    }
}

/// How long a thread keeps a task back while another one is free.
const KEPT: Duration = Duration::from_millis(1);

/// Whether `free_kept` runs.
static LOOKS: AtomicBool = AtomicBool::new(false);

/// Sees to it that no thread keeps a task back for long, now that a thread is free.
fn look_after_kept() {
    if kept_back::is_any() && !LOOKS.swap(true, Ordering::SeqCst) {
        drop(tokio().spawn(free_kept()));
    }
}

/// Hands on the tasks that other threads keep back for too long, for as long as a thread is free.
async fn free_kept() {
    loop {
        let before = kept_back::numbers();
        time::sleep(KEPT).await;
        for cell in kept_back::take_old(&before) {
            to_tokio(cell);
        }
        if kept_back::is_any() && one_is_free() {
            continue;
        }
        LOOKS.store(false, Ordering::SeqCst);
        // Somebody can have kept a task just before, and seen that this still ran.
        let goes_on = kept_back::is_any() && one_is_free();
        if !goes_on || LOOKS.swap(true, Ordering::SeqCst) {
            return;
        }
    }
}

/// Hands a task of `main` that is ready to the first thread that has nothing to do.
fn to_others(cell: Arc<Cell>) {
    to_tokio(cell);
    free_the_slot();
}

/// Tokio keeps what a thread started last for this thread, and no other one can take it from there. So this
/// takes its place, and what was there goes to where others look. It also wakes a thread, which matters when
/// no task runs here: this thread then waited for connections and timers, and if it calculated now, nobody
/// would wait for them.
fn free_the_slot() {
    drop(tokio().spawn(async {}));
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

/// Runs a task of `main` on the thread of Tokio that this is. A task that was woken while it ran goes back
/// into the queue; when the last task that runs stops, the scheduler may have ended.
///
/// Tokio then runs what it keeps for this thread, before all else: work that this task began, such as waiting
/// for the next request of a server. No other thread can take it from there, so a task that this thread kept
/// back does not run before it, but takes its place: the work goes to where a free thread finds it, and
/// Tokio runs the task here next. Otherwise the work would wait for as long as that task calculates.
fn run_on_thread(cell: &Arc<Cell>) {
    RUNS.set(true);
    run_one(cell);
    RUNS.set(false);
    if let Some(next) = kept_back::of_this_thread().and_then(Place::take) {
        to_tokio(next);
    }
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
                        "code inside `async.simulated` waited on a task or handler from outside",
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{self, Receiver};
    use std::sync::{Arc, Barrier, Mutex, PoisonError};
    use std::thread;
    use std::time::Duration;

    use asterion_runtime_fibers::fibers::{Caught, Results};
    use asterion_runtime_fibers::frames::Frame;

    use super::super::super::cells::{self, Cell, NewTask};
    use super::super::super::outside::{Parked, Work, park};
    use super::super::super::scopes::Code;
    use super::super::super::{Clock, Target, answer, current, registry};
    use super::super::run::{Place, run};
    use super::{PARKED_ONCE, tokio};

    /// Only a program that hangs waits for as long.
    const TOO_LONG: Duration = Duration::from_secs(20);

    /// Runs `body` as the first task of a scheduler of `main`, once every thread has had nothing to do: one that is
    /// new counts as free.
    fn in_main(body: impl FnOnce() + Send + 'static) {
        // Each of these tests needs all threads for itself.
        static ONE: Mutex<()> = Mutex::new(());
        let _alone = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        while PARKED_ONCE.load(Ordering::Relaxed) < tokio().metrics().num_workers() {
            thread::sleep(Duration::from_millis(1));
        }
        let root = Box::new(move || {
            body();
            answer(0)
        });
        assert_eq!(run(Clock::Real, Frame::here(), root).status, 0);
    }

    /// Starts a task from the one that runs.
    fn start(body: impl FnOnce() + Send + 'static) {
        let running = current(Target::Real).expect("a task runs");
        let new = NewTask {
            scope: None,
            number: 0,
            code: Code::Rust(Box::new(move || {
                body();
                answer(0)
            })),
            results: Results::Numbers,
            caught: Caught::No,
            held: false,
        };
        let task = Cell::new(registry::next(), &running.cell.origin(), new);
        registry::add_task(&task);
        let woken = task.queue(&mut task.hot(), Place::Back);
        cells::schedule(woken.into_iter().collect());
    }

    /// Starts tasks that keep every other thread busy until the sender goes, and waits until they do. Gives
    /// `None` on a machine with one thread.
    fn keep_the_others_busy() -> Option<mpsc::Sender<()>> {
        let others = tokio().metrics().num_workers() - 1;
        let all = Arc::new(Barrier::new(others + 1));
        let (go, held): (Vec<_>, Vec<Receiver<()>>) = (0..others).map(|_| mpsc::channel()).unzip();
        for held in held {
            let all = Arc::clone(&all);
            start(move || {
                all.wait();
                held.recv().ok();
            });
        }
        all.wait();
        let (sender, end) = mpsc::channel::<()>();
        thread::spawn(move || {
            end.recv().ok();
            drop(go);
        });
        (others > 0).then_some(sender)
    }

    // A server waits for the next request while the task of the last one calculates.
    // [EFF-21], [PRG-18]
    #[test]
    fn what_a_task_waits_for_goes_on_while_the_task_that_it_started_calculates() {
        let (tell, told) = mpsc::channel();
        in_main(move || {
            let Some(others) = keep_the_others_busy() else {
                tell.send(true).ok();
                return;
            };
            let (went_on, goes_on) = mpsc::channel();
            // No thread is free, so it runs here once this task waits, and then the others become free.
            start(move || {
                drop(others);
                tell.send(goes_on.recv_timeout(TOO_LONG).is_ok()).ok();
            });
            let parked = park(Work::Request, |deliver| {
                tokio().spawn(async move { deliver.give(Box::new(())) });
                Box::new(|| {})
            });
            assert!(matches!(parked, Parked::Done(_)));
            went_on.send(()).ok();
        });
        assert_eq!(told.recv_timeout(TOO_LONG), Ok(true));
    }

    // [EFF-32]
    #[test]
    fn the_tasks_that_a_task_starts_run_while_it_calculates() {
        let (tell, told) = mpsc::channel();
        in_main(move || {
            let Some(others) = keep_the_others_busy() else {
                tell.send(true).ok();
                return;
            };
            let (began, begins) = mpsc::channel();
            for _ in 0..3 {
                let began = began.clone();
                start(move || began.send(()).unwrap_or_default());
            }
            drop(others);
            let all = (0..3).all(|_| begins.recv_timeout(TOO_LONG).is_ok());
            tell.send(all).ok();
        });
        assert_eq!(told.recv_timeout(TOO_LONG), Ok(true));
    }
}
