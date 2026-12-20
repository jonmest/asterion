//! The threads of Tokio, one for each processor core, which run the tasks of `main` that are ready,
//! and wait for their timers.

use std::mem;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use asterion_runtime_fibers::fibers::{self, Step};
use asterion_runtime_fibers::stack;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use tokio::runtime::{Builder, Runtime};
use tokio::time;

use super::super::cells::{Cell, Hot, Thread};
use super::super::scopes::{self, Code, State};
use super::super::{After, Running, answer, enter, leave, with};
use super::run::check_end;
use super::timers::{fire, now};

/// The runtime of Tokio, with a thread for each processor core, or as many as
/// `TOKIO_WORKER_THREADS` says.
/// Input and output run on it as well (`system/reactor.rs`).
pub(crate) fn tokio() -> &'static Runtime {
    static TOKIO: OnceLock<Runtime> = OnceLock::new();
    TOKIO.get_or_init(|| {
        Builder::new_multi_thread()
            .enable_time()
            .enable_io()
            .on_thread_start(stack::guard_fibers_of_this_thread)
            .build()
            .unwrap_or_else(|_| failure::panic("the threads for tasks could not start"))
    })
}

/// Hands a task of `main` that is ready to a thread of Tokio.
pub(crate) fn spawn(cell: Arc<Cell>) {
    tokio().spawn(async move { run_on_thread(&cell) });
}

/// Does what the table put aside for the time after its lock.
pub(crate) fn after(action: After) {
    match action {
        After::Timer {
            scheduler,
            key,
            millis,
        } => {
            tokio().spawn(async move {
                time::sleep(Duration::from_millis(millis)).await;
                with(|world| {
                    let now = now(world, scheduler).max(key.due);
                    fire(world, scheduler, now);
                    check_end(world, scheduler);
                });
            });
        }
        After::Done(sender, finish) => {
            sender.send(finish).ok();
        }
    }
}

/// Runs a task of `main` on the thread of Tokio that this is. A task that was woken while it ran
/// goes back into the queue; when the last task that runs stops, the scheduler may have ended.
fn run_on_thread(cell: &Arc<Cell>) {
    step(cell);
    let again = {
        let mut hot = cell.hot();
        let again = matches!(hot.state, State::Ready);
        hot.thread = if again { Thread::Queued } else { Thread::Off };
        again
    };
    if again {
        spawn(Arc::clone(cell));
        return;
    }
    if cell.active.fetch_sub(1, Ordering::AcqRel) == 1 {
        with(|world| check_end(world, cell.scheduler));
    }
}

/// Runs a task that is ready until it ends or waits. A wait for a scheduler further out puts this
/// one aside as a whole.
pub(super) fn step(cell: &Arc<Cell>) {
    let Some((fiber, answer)) = start(cell) else {
        return;
    };
    let running = Running {
        scheduler: cell.scheduler,
        task: cell.id,
        clock: cell.clock,
        cell: Arc::clone(cell),
    };
    let mut answer = answer;
    loop {
        enter(running.clone());
        let stepped = fibers::step(fiber, answer);
        leave();
        match stepped {
            Step::Ended(ended) => {
                with(|world| scopes::ended(world, cell.id, ended));
                fibers::free(fiber);
                return;
            }
            Step::Waits(target) if target == cell.scheduler => return,
            Step::Waits(target) => {
                answer = fibers::wait(target).unwrap_or_else(|| {
                    failure::panic(
                        "code inside `async.simulate` waited on a task or handler from outside",
                    )
                });
            }
        }
    }
}

/// Marks a task that is ready as running, and gives back its fiber and its answer. A task that
/// starts takes its code from the table, so that a cancel finds it either ready or running.
fn start(cell: &Cell) -> Option<(u64, Pair)> {
    {
        let mut hot = cell.hot();
        if !matches!(hot.state, State::Ready) {
            return None;
        }
        if hot.fiber != 0 {
            return Some((hot.fiber, running(&mut hot)));
        }
    }
    let (code, caught, answer) = with(|world| {
        let found = world.tasks.get_mut(&cell.id)?;
        let mut hot = found.cell.hot();
        if !matches!(hot.state, State::Ready) {
            return None;
        }
        let code: Box<dyn FnOnce() -> Pair + Send> =
            match mem::replace(&mut found.code, Code::Started) {
                Code::Rust(code) => code,
                Code::Closure(closure) => Box::new(move || closure.call()),
                Code::Started | Code::Ended => return None,
            };
        Some((code, found.caught, running(&mut hot)))
    })?;
    let fiber = fibers::task(code, caught);
    cell.hot().fiber = fiber;
    Some((fiber, answer))
}

/// Marks a task as running on this thread, and takes its answer.
fn running(hot: &mut Hot) -> Pair {
    hot.state = State::Running;
    hot.thread = Thread::On;
    mem::replace(&mut hot.answer, answer(0))
}
