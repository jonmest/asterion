//! A client that goes away before its answer is whole cancels the task of its request function, as
//! on JavaScript, so that its `defer` expressions run (PRG-18).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use asterion_runtime_tasks as tasks;

/// What a request and its answer know of whether its client went away.
#[derive(Debug, Default)]
pub(crate) struct Gone {
    /// The task whose request function answers the request now, or 0.
    task: AtomicU64,
    /// The answer was sent whole, or the client went away already.
    over: AtomicBool,
    /// The client went away before its answer was whole.
    has_left: AtomicBool,
    /// Its answer has no end of its own (`finishing.rs`).
    pub(super) is_endless: AtomicBool,
}

impl Gone {
    /// A new watch for a request whose answer has not been sent.
    pub(crate) fn new() -> Arc<Gone> {
        Arc::new(Gone::default())
    }

    /// The answer was sent whole: nothing is cancelled anymore.
    fn sent(&self) {
        self.over.store(true, Ordering::SeqCst);
    }

    /// The client went away: cancels the task of the request function, if one runs.
    pub(crate) fn left(&self) {
        if self.over.swap(true, Ordering::SeqCst) {
            return;
        }
        self.has_left.store(true, Ordering::SeqCst);
        self.stop();
    }

    /// Whether the client went away before its answer was whole, so that writing it fails.
    pub(crate) fn has_left(&self) -> bool {
        self.has_left.load(Ordering::SeqCst)
    }

    /// Whether a task answers the request now.
    pub(crate) fn has_task(&self) -> bool {
        self.task.load(Ordering::SeqCst) != 0
    }

    /// The server ends: cancels the task of the request function, if one runs.
    pub(crate) fn stop(&self) {
        let task = self.task.load(Ordering::SeqCst);
        if task != 0 {
            tasks::cancel_task(task);
        }
    }

    /// Notes the task whose request function answers the request, or 0 when it ended. A client
    /// that went away before found no task to cancel, so the task is cancelled here: `left` and
    /// this each write before they read, so at least one of them sees the other.
    pub(crate) fn answered_by(&self, task: u64) {
        self.task.store(task, Ordering::SeqCst);
        if task != 0 && self.over.load(Ordering::SeqCst) {
            tasks::cancel_task(task);
        }
    }
}

/// Calls `left` when it is dropped before `sent`: hyper drops the work of a request whose
/// connection closed.
pub(crate) struct Watch(Option<Arc<Gone>>);

impl Watch {
    pub(crate) fn new(gone: Arc<Gone>) -> Watch {
        Watch(Some(gone))
    }

    /// The answer was sent whole: nothing is cancelled anymore.
    pub(crate) fn sent(&self) {
        if let Some(gone) = &self.0 {
            gone.sent();
        }
    }

    /// Another `Watch` of the same request goes on from here.
    pub(crate) fn pass_on(mut self) {
        self.0 = None;
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(gone) = &self.0 {
            gone.left();
        }
    }
}
