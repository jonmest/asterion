//! The reactor: the threads of Tokio that do input and output, and the one way in which code of
//! the runtime library waits for them (decision 0029).
//!
//! `wait` runs a future on those threads, unless its first poll on the thread of the task finds it
//! done. A task of `main` is put aside meanwhile, so other tasks run (`tasks::park`); outside of
//! tasks, the thread waits for the future itself. Asterion values
//! never cross into a future: the caller turns its arguments into Rust values before, and the
//! result into Asterion values after, on its own thread.

use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_tasks as tasks;
pub use asterion_runtime_tasks::Work;
pub use asterion_runtime_tasks::{Begun, Stop, Stopped, begin, begin_for};
use asterion_runtime_tasks::{Deliver, Parked};
use tokio::runtime::Handle;
use tokio::task;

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

/// Polls the future once for the task that waits for it, and gives it the result. It is over when that came, and when
/// the task was cancelled. A cancel cannot come between the two, or what the future took would be lost.
fn step<T: Send + 'static>(
    deliver: &Deliver,
    future: Pin<&mut impl Future<Output = T>>,
    context: &mut Context<'_>,
) -> Poll<()> {
    {
        let Some(_running) = deliver.step() else {
            return Poll::Ready(());
        };
        if let Poll::Ready(value) = future.poll(context) {
            deliver.give(Box::new(value));
            return Poll::Ready(());
        }
    }
    if deliver.is_wanted() {
        Poll::Pending
    } else {
        Poll::Ready(())
    }
}

/// Waits until `future`, which does `work`, is done, and gives back what it gave.
pub fn wait<T, F>(work: Work, future: F) -> Waited<T>
where
    T: Send + 'static,
    F: Future<Output = T> + Send + 'static,
{
    let mut future = Some(future);
    let parked = tasks::park(work, |deliver| {
        let Some(future) = future.take() else {
            failure::panic("a future was started twice")
        };
        // Work that can be done at once, such as a part that fits into its channel, is done here,
        // on the stack of the task, without a piece of work of its own. Otherwise the threads poll it again.
        let mut future = Box::pin(future);
        let mut there = Context::from_waker(Waker::noop());
        if step(&deliver, future.as_mut(), &mut there).is_ready() {
            return Box::new(|| {});
        }
        let work = begin(poll_fn(move |context| {
            step(&deliver, future.as_mut(), context)
        }));
        Box::new(move || work.stop())
    });
    match parked {
        Parked::Done(value) => match value.downcast::<T>() {
            Ok(value) => Waited::Done(*value),
            Err(_) => failure::panic("a future gave a value of another type"),
        },
        Parked::Stopped(stop) => Waited::Stopped(stop),
        Parked::Outside => match future.take() {
            // `main` waits here, outside of every scope, until it is asked to stop.
            Some(future) => match block_on(race::unless(future, tasks::main_must_stop())) {
                Some(value) => Waited::Done(value),
                None => Waited::Stopped(tasks::stop_main()),
            },
            None => failure::panic("a future was started twice"),
        },
    }
}

/// Waits as `wait` does, for a future that runs on the threads of the reactor only. The timers and
/// connections of a client can only be made there, so the first poll, which is on the thread of the
/// task, does nothing.
pub fn wait_there<T, F>(work: Work, future: F) -> Waited<T>
where
    T: Send + 'static,
    F: Future<Output = T> + Send + 'static,
{
    let mut is_there = false;
    let there = poll_fn(move |context| {
        if is_there {
            return Poll::Ready(());
        }
        is_there = true;
        context.waker().wake_by_ref();
        Poll::Pending
    });
    wait(work, async move {
        there.await;
        future.await
    })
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
    if !tasks::in_task() {
        return match tasks::stop_main_here() {
            Some(stop) => Waited::Stopped(stop),
            None => Waited::Done(code()),
        };
    }
    match wait(work, tokio().spawn_blocking(code)) {
        Waited::Done(Ok(value)) => Waited::Done(value),
        Waited::Done(Err(_)) => failure::panic("work for the file system stopped"),
        Waited::Stopped(stop) => Waited::Stopped(stop),
    }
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
    use super::{Waited, Work, wait, wait_blocking, wait_there};

    #[test]
    fn outside_of_tasks_the_thread_waits() {
        assert!(matches!(wait(Work::File, async { 7 }), Waited::Done(7)));
        assert!(matches!(
            wait_there(Work::File, async { 9 }),
            Waited::Done(9)
        ));
        assert!(matches!(wait_blocking(Work::File, || 8), Waited::Done(8)));
    }
}
