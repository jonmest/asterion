//! The threads of Tokio, one for each processor core, which run the tasks of `main` that are ready,
//! and wait for their timers.

use std::env;
use std::future::Future;
use std::mem;
use std::num::NonZeroUsize;
use std::panic;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use asterion_runtime_fibers::fibers::{self, Step};
use asterion_runtime_fibers::{stack, threads};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use tokio::runtime::{Builder, EnterGuard, Runtime};
use tokio::task::JoinHandle;
use tokio::time;

use super::super::cells::{Cell, Hot, Thread};
use super::super::scopes::{self, Code, State};
use super::super::{After, Running, answer, enter, leave, with};
use super::queues::{self, Ready, Turn};
use super::rounds;
use super::run::{Place, check_end};
use super::timers::{fire, rearm, time};
use super::{spares, watcher, work};

/// The runtime of Tokio, with a thread for each processor core, or as many as
/// `TOKIO_WORKER_THREADS` says.
/// Input and output run on it as well (`reactor.rs` of `asterion-runtime-io`).
pub(super) fn tokio() -> &'static Runtime {
    static TOKIO: OnceLock<Runtime> = OnceLock::new();
    TOKIO.get_or_init(|| {
        // Tokio panics if the system refuses a thread, and has no other way to say so.
        let hook = panic::take_hook();
        panic::set_hook(Box::new(|_| {
            failure::panic(
                "the system did not start another thread for the tasks of the program: is there a \
                 limit, such as `ulimit -u`?",
            )
        }));
        let workers = workers();
        let built = Builder::new_multi_thread()
            .worker_threads(workers + spares::beside(workers))
            .enable_time()
            .enable_io()
            .on_thread_start(|| {
                stack::guard_fibers_of_this_thread();
                threads::enter();
            })
            .on_thread_park(rounds::parks)
            .on_thread_unpark(rounds::goes_on)
            .on_thread_stop(threads::leave)
            .build();
        panic::set_hook(hook);
        watcher::start(workers);
        built.unwrap_or_else(|problem| {
            failure::panic(&format!("the threads for tasks could not start: {problem}"))
        })
    })
}

/// The runtime for waits on the thread of `main`, outside of every task: the thread that waits is its
/// only thread, and it starts no workers or watcher.
pub(super) fn main_tokio() -> &'static Runtime {
    static MAIN: OnceLock<Runtime> = OnceLock::new();
    MAIN.get_or_init(|| {
        Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap_or_else(|problem| {
                failure::panic(&format!(
                    "the thread for waiting could not start: {problem}"
                ))
            })
    })
}

/// How many threads run tasks: one for each processor core that the program may use, or as many as
/// `TOKIO_WORKER_THREADS` says.
fn workers() -> usize {
    match number_of("TOKIO_WORKER_THREADS") {
        Some(0) => failure::panic("`TOKIO_WORKER_THREADS` has to be a whole number above 0"),
        Some(asked) => asked,
        None => thread::available_parallelism().map_or(1, NonZeroUsize::get),
    }
}

/// The whole number that a variable of the environment has, if it is set.
pub(super) fn number_of(variable: &str) -> Option<usize> {
    let number = env::var_os(variable)?;
    let number = number.to_str().and_then(|text| text.parse().ok());
    if number.is_none() {
        failure::panic(&format!("`{variable}` has to be a whole number"));
    }
    number
}

/// The threads of Tokio, for the rest of the runtime library. This has no way to start work on Tokio itself, which
/// would lie where only one thread finds it: [`begin`](super::work::begin) is how work starts.
#[derive(Clone, Copy)]
pub struct Threads(&'static Runtime);

/// The threads that run the tasks of `main`, and input and output.
#[must_use]
pub fn threads_of_tokio() -> Threads {
    Threads(tokio())
}

/// The runtime that waits on the thread of `main` outside of every task.
#[must_use]
pub fn threads_of_main() -> Threads {
    Threads(main_tokio())
}

impl Threads {
    /// Waits for `future` on this thread, which is none of them.
    pub fn block_on<T>(self, future: impl Future<Output = T>) -> T {
        self.0.block_on(future)
    }

    /// Lets this thread make timers and connections until what this gives is dropped.
    pub fn enter(self) -> EnterGuard<'static> {
        self.0.enter()
    }

    /// Runs `code`, which blocks its thread, on a thread for such work.
    pub fn spawn_blocking<T: Send + 'static>(
        self,
        code: impl FnOnce() -> T + Send + 'static,
    ) -> JoinHandle<T> {
        self.0.spawn_blocking(code)
    }
}

/// Hands a task of `main` that is ready to this thread, or to another one if this one runs no tasks.
pub(crate) fn hand_on(cell: Arc<Cell>, place: Place) {
    let turn = match place {
        Place::Front => Turn::Next,
        Place::Back => Turn::Last,
    };
    queues::put(Ready::Task(cell), turn);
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
            work::begin(async move {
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

/// Runs a task of `main` until it waits or ended.
pub(super) fn run_one(cell: Arc<Cell>) {
    let cell = step(cell);
    let again = {
        let mut hot = cell.hot();
        let again = matches!(hot.state, State::Ready);
        hot.thread = if again { Thread::Queued } else { Thread::Off };
        again
    };
    if again {
        queues::put(Ready::Task(cell), Turn::Last);
        return;
    }
    if cell.counts().busy.fetch_sub(1, Ordering::AcqRel) == 1 {
        with(|world| check_end(world, cell.scheduler));
    }
}

/// Runs a task that is ready until it ends or waits. A wait for a scheduler further out puts this
/// one aside as a whole. Gives back the task whose code the fiber ran last: the body of a scope
/// that runs on the fiber of the task that opened it, or that task again once the body ended.
pub(super) fn step(cell: Arc<Cell>) -> Arc<Cell> {
    let Some((fiber, answer)) = start(&cell) else {
        return cell;
    };
    let mut running = Running {
        scheduler: cell.scheduler,
        task: cell.id,
        clock: cell.clock,
        cell,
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
                        "code inside `async.simulated` cannot wait for a task or a handler outside \
                         of it",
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
                Code::Closure(closure) => {
                    let handlers = cell.scope.as_ref().map_or(0, |scope| scope.handlers);
                    Box::new(move || closure.call(handlers))
                }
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
    use super::super::work;
    use super::{threads_of_main, workers};
    use tokio::runtime::{Handle, RuntimeFlavor};
    use tokio::time;

    /// Only a program that hangs waits for as long.
    const TOO_LONG: Duration = Duration::from_secs(20);

    /// Runs `body` as the first task of a scheduler of `main`.
    fn in_main(body: impl FnOnce() + Send + 'static) {
        // Each of these tests needs all threads for itself.
        static ONE: Mutex<()> = Mutex::new(());
        let _alone = ONE.lock().unwrap_or_else(PoisonError::into_inner);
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
        cells::schedule(woken);
    }

    /// Starts tasks that keep every other thread but the spare ones busy until the sender goes, and waits until they do.
    fn keep_the_others_busy() -> mpsc::Sender<()> {
        let others = workers() - 1;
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
        sender
    }

    // Waits outside of tasks need no threads for tasks, only the thread that waits.
    // [PRG-11]
    #[test]
    fn waiting_outside_tasks_runs_on_one_thread_without_workers() {
        let threads = threads_of_main();
        let flavor = threads.block_on(async { Handle::current().runtime_flavor() });
        assert_eq!(flavor, RuntimeFlavor::CurrentThread);
        let seven =
            threads.block_on(async { tokio::task::spawn_blocking(|| 7).await.unwrap_or_default() });
        assert_eq!(seven, 7);
    }

    // A server waits for the next request while the task of the last one calculates.
    // [EFF-21], [PRG-18]
    #[test]
    fn what_a_task_waits_for_goes_on_while_the_task_that_it_started_calculates() {
        let (tell, told) = mpsc::channel();
        in_main(move || {
            let others = keep_the_others_busy();
            let (went_on, goes_on) = mpsc::channel();
            // No thread is free, so it runs here once this task waits, and then the others become free.
            start(move || {
                drop(others);
                tell.send(goes_on.recv_timeout(TOO_LONG).is_ok()).ok();
            });
            let parked = park(Work::Request, |deliver| {
                work::begin(async move { deliver.give(Box::new(())) });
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
            let others = keep_the_others_busy();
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

    fn waits_for_a_timer() {
        let parked = park(Work::Request, |deliver| {
            work::begin(async move {
                time::sleep(Duration::from_millis(1)).await;
                deliver.give(Box::new(()));
            });
            Box::new(|| {})
        });
        assert!(matches!(parked, Parked::Done(_)));
    }

    // It also waits for a timer meanwhile, which only a thread of Tokio can.
    // [EFF-32]
    #[test]
    fn a_short_task_runs_while_as_many_calculate_as_there_are_threads() {
        let (tell, told) = mpsc::channel();
        in_main(move || {
            let others = keep_the_others_busy();
            let (went_on, goes_on) = mpsc::channel();
            start(move || {
                waits_for_a_timer();
                went_on.send(()).ok();
            });
            tell.send(goes_on.recv_timeout(TOO_LONG).is_ok()).ok();
            drop(others);
        });
        assert_eq!(told.recv_timeout(TOO_LONG), Ok(true));
    }
}
