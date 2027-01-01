//! The reactor: the threads of Tokio that do input and output, and the one way in which code of
//! the runtime library waits for them (decision 0029).
//!
//! `wait` asks a future on the thread of the task, which is one of those threads, and nothing is made or locked if it
//! is done. Otherwise the task is put aside, so other tasks run (`tasks::park`), and whatever the future waits for
//! wakes it on any of the threads. Outside of tasks, the thread waits for the future itself. Asterion values
//! never cross into a future: the caller turns its arguments into Rust values before, and the
//! result into Asterion values after, on its own thread.

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::sync::{Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_tasks as tasks;
pub use asterion_runtime_tasks::Work;
use asterion_runtime_tasks::{Asker, Parked};
pub use asterion_runtime_tasks::{Begun, Stop, Stopped, begin, begin_for};
use tokio::runtime::Handle;
use tokio::task::{self, JoinHandle, coop};

use crate::race;

/// How waiting for a future ended.
pub enum Waited<T> {
    /// The future gave this.
    Done(T),
    /// The task was cancelled meanwhile, and the future was dropped: its stop signal.
    Stopped(Pair),
}

/// The threads of Tokio, which run the tasks of `main` as well. They start at the first use, so that a test, which
/// runs in a process of its own, starts its own. Work on them starts with [`begin`] or [`begin_for`].
#[must_use]
pub fn tokio() -> tasks::Threads {
    tasks::threads_of_tokio()
}

/// Waits for `future` on this thread. A thread of Tokio hands its other work to another thread
/// meanwhile, as Tokio does not let a thread of it block otherwise.
pub fn block_on<T>(future: impl Future<Output = T>) -> T {
    if Handle::try_current().is_ok() {
        task::block_in_place(|| tokio().block_on(future))
    } else {
        tokio().block_on(future)
    }
}

/// Waits until `future`, which does `work`, is done, and gives back what it gave. A task that was asked to stop does so
/// before the future is asked for anything.
pub fn wait<T, F>(work: Work, future: F) -> Waited<T>
where
    T: Send + 'static,
    F: Future<Output = T> + Send + 'static,
{
    match tasks::asker() {
        Asker::Task => {}
        Asker::Main => return wait_here(future),
        Asker::Stopped(stop) => return Waited::Stopped(stop),
    }
    let mut future = Box::pin(future);
    // Much is there already, such as bytes that came meanwhile, or room in a channel. Then nothing is made for the wait.
    // A cancel that comes during this finds a task that runs, which goes on with what it got.
    let mut nobody = Context::from_waker(Waker::noop());
    match future.as_mut().poll(&mut nobody) {
        Poll::Ready(value) => Waited::Done(value),
        Poll::Pending => wait_aside(work, future),
    }
}

/// The same for a future that does not move while it waits, such as that of a task that is waited
/// for. A future that is ready is asked on the stack, so nothing is taken from the heap for it.
pub fn wait_unpin<T, F>(work: Work, mut future: F) -> Waited<T>
where
    T: Send + 'static,
    F: Future<Output = T> + Send + Unpin + 'static,
{
    match tasks::asker() {
        Asker::Task => {}
        Asker::Main => return wait_here(future),
        Asker::Stopped(stop) => return Waited::Stopped(stop),
    }
    let mut nobody = Context::from_waker(Waker::noop());
    match Pin::new(&mut future).poll(&mut nobody) {
        Poll::Ready(value) => Waited::Done(value),
        Poll::Pending => wait_aside(work, Box::pin(future)),
    }
}

/// Puts the task aside until the future is done, which was not when it was asked. The program has this once for each
/// type of result, and not once for each future.
fn wait_aside<T: Send + 'static>(
    work: Work,
    mut future: Pin<Box<dyn Future<Output = T> + Send>>,
) -> Waited<T> {
    waited(tasks::park(work, |deliver| {
        let work = tasks::begin_here(poll_fn(move |context| {
            deliver.step(|| future.as_mut().poll(context))
        }));
        Box::new(move || work.stop())
    }))
}

fn waited<T>(parked: Parked<T>) -> Waited<T> {
    match parked {
        Parked::Done(value) => Waited::Done(value),
        Parked::Stopped(stop) => Waited::Stopped(stop),
        Parked::Outside => failure::panic("a task was gone before it waited"),
    }
}

/// Waits on the thread of `main`, outside of every scope, until the future is done or `main` is asked to stop.
/// One runtime serves this thread, so waiting starts no thread for tasks.
fn wait_here<T>(future: impl Future<Output = T>) -> Waited<T> {
    // Two test threads can wait at once; the thread of `main` in a program is one.
    static ALONE: Mutex<()> = Mutex::new(());
    let _alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
    match tasks::threads_of_main().block_on(race::unless(future, tasks::main_must_stop())) {
        Some(value) => Waited::Done(value),
        None => Waited::Stopped(tasks::stop_main()),
    }
}

/// Runs `code` on a thread that may block, on the runtime that calls this if it has one, or else those of
/// the tasks of `main`.
pub fn spawn_blocking<T: Send + 'static>(
    code: impl FnOnce() -> T + Send + 'static,
) -> JoinHandle<T> {
    match Handle::try_current() {
        Ok(handle) => handle.spawn_blocking(code),
        Err(_) => tokio().spawn_blocking(code),
    }
}

/// The stop signal of the task or of `main`, if it was asked to stop: for an operation that takes something which is
/// there already, and so does not wait.
#[must_use]
pub fn stops() -> Option<Pair> {
    match tasks::asker() {
        Asker::Stopped(stop) => Some(stop),
        Asker::Task | Asker::Main => None,
    }
}

/// Whether the task may do something on its thread that would not have to wait. Tokio gives it a number of turns, which
/// connections and channels count as well. After them, it has to wait once, so that others on the thread get theirs.
#[must_use]
pub fn has_turn() -> bool {
    if !coop::has_budget_remaining() {
        return false;
    }
    let mut nobody = Context::from_waker(Waker::noop());
    let Poll::Ready(turn) = coop::poll_proceed(&mut nobody) else {
        return false;
    };
    turn.made_progress();
    true
}

/// What became of the turn of a task.
#[derive(Debug, Clone, Copy)]
pub enum Turn {
    /// It has one, so something else than that kept it from going on.
    Here,
    /// It had none left, and has new ones after the others on its thread had theirs.
    Back,
    /// It was asked to stop while it waited for them.
    Stopped(Pair),
}

/// Lets the others on the thread go first if the task has no turn left. That needs no other thread and no call.
#[must_use]
pub fn turn(work: Work) -> Turn {
    if has_turn() {
        return Turn::Here;
    }
    let others = poll_fn(|context| {
        if coop::has_budget_remaining() {
            return Poll::Ready(());
        }
        // Behind all others in the line.
        context.waker().wake_by_ref();
        Poll::Pending
    });
    match wait(work, others) {
        Waited::Done(()) => Turn::Back,
        Waited::Stopped(stop) => Turn::Stopped(stop),
    }
}

/// Runs `code`, which does `work` and blocks its thread, on a thread of Tokio for such work, and
/// waits for it. Outside of every task, it runs on the thread of `main`.
pub fn wait_blocking<T, W>(work: Work, code: W) -> Waited<T>
where
    T: Send + 'static,
    W: FnOnce() -> T + Send + 'static,
{
    wait_boxed(work, Box::new(code))
}

/// The same for code of one type, so that the program has the code that waits once for each type of result,
/// and not once for each thing that is done.
fn wait_boxed<T: Send + 'static>(
    work: Work,
    code: Box<dyn FnOnce() -> T + Send + 'static>,
) -> Waited<T> {
    match tasks::asker() {
        Asker::Task => {}
        Asker::Main => return Waited::Done(code()),
        Asker::Stopped(stop) => return Waited::Stopped(stop),
    }
    waited(tasks::park(work, |deliver| {
        // Its thread gives the task the result itself. Nothing stops it: a task that is cancelled does not wait for it.
        drop(tokio().spawn_blocking(move || deliver.give(code())));
        Box::new(|| {})
    }))
}

/// Runs `code`, which changes something outside of the program, as [`wait_blocking`] does. A task that is cancelled
/// meanwhile stops after it. `code` hears of that, so that it can end where it can be left.
pub fn change_blocking<T, W>(work: Work, code: W) -> Waited<T>
where
    T: Send + 'static,
    W: FnOnce(&tasks::Asked) -> T + Send + 'static,
{
    change_boxed(work, Box::new(code))
}

/// Code that changes something, and hears whether its task was asked to stop.
type Change<T> = Box<dyn FnOnce(&tasks::Asked) -> T + Send>;

fn change_boxed<T: Send + 'static>(work: Work, code: Change<T>) -> Waited<T> {
    match tasks::to_the_end(|asked| wait_boxed(work, Box::new(move || code(&asked)))) {
        Ok((_, Some(stop))) | Err(stop) => Waited::Stopped(stop),
        Ok((waited, None)) => waited,
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;

    use super::{Waited, Work, spawn_blocking, wait, wait_blocking, wait_unpin};

    // [PRG-11]
    #[test]
    fn outside_of_tasks_the_thread_waits() {
        assert!(matches!(wait(Work::File, async { 7 }), Waited::Done(7)));
        assert!(matches!(wait_blocking(Work::File, || 8), Waited::Done(8)));
        let seven = wait(Work::Input, async {
            spawn_blocking(|| 7).await.unwrap_or_default()
        });
        assert!(matches!(seven, Waited::Done(7)));
        assert!(matches!(wait_unpin(Work::File, ready(9)), Waited::Done(9)));
    }
}
