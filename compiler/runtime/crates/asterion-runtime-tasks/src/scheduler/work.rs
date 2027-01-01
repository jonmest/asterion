//! Work of the runtime library that waits, such as that of a connection, as the threads run it beside the tasks
//! of the program. It is a future that is woken into the line of the thread on which that happens (`queues.rs`).
//!
//! `tokio::spawn` would do the same, but what a task wakes last would then lie where only its own thread finds it,
//! and wait for as long as the task calculates.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Wake, Waker};

use tokio::sync::oneshot::{self, Receiver};
use tokio::task::coop;

use super::queues::{self, Ready, Turn};

type Work = Pin<Box<dyn Future<Output = ()> + Send>>;

/// The states of a piece of work. It waits for something:
const WAITS: u8 = 0;
/// It was woken, and is in a line.
const READY: u8 = 1;
/// A thread runs it.
const RUNS: u8 = 2;
/// A thread runs it, and it was woken meanwhile.
const RUNS_AND_WOKEN: u8 = 3;
/// It ended.
const ENDED: u8 = 4;

/// A piece of work, which runs one step after the other.
pub(super) struct Step {
    state: AtomicU8,
    /// Whether it was asked to stop.
    stops: AtomicBool,
    /// None once it ended.
    work: Mutex<Option<Work>>,
}

impl Step {
    /// A piece of work that is ready to run, and has to be put into a line.
    pub(super) fn new(work: impl Future<Output = ()> + Send + 'static) -> Arc<Step> {
        Arc::new(Step {
            state: AtomicU8::new(READY),
            stops: AtomicBool::new(false),
            work: Mutex::new(Some(Box::pin(work))),
        })
    }

    /// Runs the work until it waits for something or ended.
    pub(super) fn poll(self: Arc<Self>) {
        self.state.store(RUNS, Ordering::SeqCst);
        let ended = {
            let waker = Waker::from(Arc::clone(&self));
            let mut work = self.work.lock().unwrap_or_else(PoisonError::into_inner);
            let ended = self.stops.load(Ordering::SeqCst)
                || work.as_mut().is_none_or(|work| {
                    let mut context = Context::from_waker(&waker);
                    work.as_mut().poll(&mut context).is_ready()
                });
            if ended { Some(work.take()) } else { None }
        };
        if let Some(work) = ended {
            self.state.store(ENDED, Ordering::SeqCst);
            // What it held can wake others, which may look at this one.
            drop(work);
            return;
        }
        // Work that has read and written as often as Tokio lets it in one go stops as well, and is not done. Tokio keeps
        // its waker in a list of this thread then, and looks there before the thread sleeps. A thread that goes to rest
        // (`spares.rs`) does not come to that, so the work goes back into the line by itself.
        let has_turns = coop::has_budget_remaining();
        let waits = has_turns && self.change(RUNS, WAITS);
        if !waits {
            self.state.store(READY, Ordering::SeqCst);
            queues::put(Ready::Work(self), Turn::Last);
        }
    }

    fn change(&self, from: u8, to: u8) -> bool {
        let changed = self
            .state
            .compare_exchange(from, to, Ordering::SeqCst, Ordering::SeqCst);
        changed.is_ok()
    }
}

impl Wake for Step {
    fn wake(self: Arc<Self>) {
        self.wake_by_ref();
    }

    fn wake_by_ref(self: &Arc<Self>) {
        loop {
            match self.state.load(Ordering::SeqCst) {
                WAITS => {
                    if self.change(WAITS, READY) {
                        queues::put(Ready::Work(Arc::clone(self)), Turn::Next);
                        return;
                    }
                }
                RUNS => {
                    if self.change(RUNS, RUNS_AND_WOKEN) {
                        return;
                    }
                }
                _ => return,
            }
        }
    }
}

/// Stops a piece of work: what it has is dropped at its next step, on a thread of Tokio.
#[derive(Clone)]
pub struct Stop(Arc<Step>);

impl Stop {
    /// Stops the work, unless it ended.
    pub fn stop(&self) {
        self.0.stops.store(true, Ordering::SeqCst);
        self.0.wake_by_ref();
    }
}

/// The work was stopped before it had a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

/// A piece of work that runs, and gives its result to whoever waits for this.
pub struct Begun<T> {
    stop: Stop,
    result: Receiver<T>,
}

impl<T> Begun<T> {
    /// Stops the work, unless it ended.
    pub fn stop(&self) {
        self.stop.stop();
    }

    /// What stops the work.
    #[must_use]
    pub fn stopper(&self) -> Stop {
        self.stop.clone()
    }
}

impl<T> Future for Begun<T> {
    type Output = Result<T, Stopped>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Result<T, Stopped>> {
        let result = Pin::new(&mut self.result).poll(context);
        result.map(|result| result.map_err(|_| Stopped))
    }
}

/// Begins a piece of work, whose result nobody waits for.
pub fn begin<T>(work: impl Future<Output = T> + Send + 'static) -> Stop {
    // In a place of its own: the block would hold it twice, as it got it and as it waits for it, for as long as it runs,
    // and the work of a connection has thousands of bytes.
    let work = Box::pin(work);
    begin_step(async move { drop(work.await) })
}

fn begin_step(work: impl Future<Output = ()> + Send + 'static) -> Stop {
    let step = Step::new(work);
    queues::put(Ready::Work(Arc::clone(&step)), Turn::Next);
    Stop(step)
}

/// Begins a piece of work with its first step on this thread, which has asked already and knows that the work has to
/// wait. So whatever it waits for wakes it from then on, without a turn through the line only to say so.
pub fn begin_here(work: impl Future<Output = ()> + Send + 'static) -> Stop {
    let step = Step::new(work);
    Arc::clone(&step).poll();
    Stop(step)
}

/// Begins a piece of work whose result somebody waits for.
pub fn begin_for<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> Begun<T> {
    let (sender, result) = oneshot::channel();
    // As in `begin`.
    let work = Box::pin(work);
    let stop = begin_step(async move {
        sender.send(work.await).ok();
    });
    Begun { stop, result }
}
