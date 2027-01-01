//! The code of the program that answers one call: a panic ends only that call, and so does the client
//! that leaves (PRG-237, PRG-75).

use std::sync::Arc;

use asterion_runtime_fibers::calls;
use asterion_runtime_http as web;
use asterion_runtime_http::Ended;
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
    let watch = Watch::new(link, tasks::running_task());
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
struct Watch(Option<Arc<Call>>);

impl Watch {
    fn new(link: u64, task: Option<u64>) -> Watch {
        let (Some(task), Some(call)) = (task, operations::call_of(link)) else {
            return Watch(None);
        };
        call.answered_by(task);
        Watch(Some(call))
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(call) = &self.0 {
            call.answered_by(0);
        }
    }
}
