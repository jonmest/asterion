//! The code of the program that answers one call: a panic ends only that call, and so does the client
//! that leaves (PRG-237, PRG-75).

use std::sync::{Arc, Mutex, PoisonError};

use asterion_runtime_fibers::calls;
use asterion_runtime_http as web;
use asterion_runtime_http::Ended;
use asterion_runtime_io::reactor;
use asterion_runtime_io::reactor::Begun;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::requests::Of;
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Answers;

use crate::calls::Call;
use crate::exports::operations;

/// `grpc_call_handler(link, method, handler)`: calls the function that answers a call, whose task
/// keeps the name of the method meanwhile, and gives back whether it ended without a panic, which
/// ends only this call (PRG-100), or its stop signal. When the client leaves, the task is cancelled.
#[must_use]
pub fn call_handler(link: u64, method: u64, handler: u64, handlers: u64) -> Pair {
    let before = tasks::keep(Some(tasks::Kept {
        answers: Answers::Call(objects::field(link, 0)),
        value: method,
        handlers,
        flag: false,
    }));
    let watch = operations::call_of(link)
        .zip(tasks::running_task())
        .map(|(call, task)| Watch::new(&call, task));
    let ended = web::border(|| calls::call(handler, handlers, &[]));
    drop(watch);
    tasks::keep(before);
    match ended {
        Ended::Panicked => Pair {
            value: 0,
            status: 0,
        },
        Ended::Other(ended) if ended.status != 0 => ended,
        Ended::Other(_) => Pair {
            value: 1,
            status: 0,
        },
    }
}

/// `grpc_panic(link)`: the first panic of a call that nobody took yet, as an `Option` of `Panic`.
#[must_use]
pub fn panic_of(link: u64) -> u64 {
    web::some_panic(Of::Call(objects::field(link, 0)))
}

/// Cancels the task that answers a call when its client leaves, until it is dropped.
struct Watch {
    /// The task, or `None` once it does not answer the call any more.
    task: Arc<Mutex<Option<u64>>>,
    waiting: Begun<()>,
}

impl Watch {
    fn new(call: &Call, task: u64) -> Watch {
        let task = Arc::new(Mutex::new(Some(task)));
        let left = call.left();
        let watched = Arc::clone(&task);
        let waiting = reactor::begin_for(async move {
            if left.await {
                // The lock is held meanwhile, so the task is still the one of the call.
                let task = watched.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(task) = *task {
                    tasks::cancel_task(task);
                }
            }
        });
        Watch { task, waiting }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        *self.task.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.waiting.stop();
    }
}
