//! What the task that opened a scope gets when all tasks of the scope ended.

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;

use super::super::{World, answer, cancelled, option};
use super::scope::{Scope, Timeout};

/// How a scope ended, for the task that opened it.
#[derive(Clone, Copy)]
pub(super) struct Ending {
    pub(super) failure: Option<Pair>,
    pub(super) result: Option<u64>,
    /// Whether the task that opened it was cancelled.
    pub(super) cancel: bool,
    pub(super) signal: u64,
    pub(super) timeout: Timeout,
}

/// What the task that opened a scope gets when it ended, and whether that is an object.
pub(super) fn reply(world: &mut World, ended: &Scope, ending: Ending) -> (Pair, Results) {
    let reply = match (ending.failure, ending.cancel, ending.timeout) {
        (Some(failed), false, _) => (failed, Results::Numbers),
        (Some(failed), true, _) => {
            world.drop_failure(failed);
            (cancelled(ending.signal), Results::Numbers)
        }
        (None, true, _) => (cancelled(ending.signal), Results::Numbers),
        // A body that ended before a cancel reached it has its result, also if the time is up: what it took out of a
        // channel is nowhere else any more. One that was stopped has none.
        (None, false, Timeout::Up | Timeout::Running(_) | Timeout::Waiting(_)) => {
            let value = option(ending.result, ended.results);
            return (answer(value), Results::Objects);
        }
        (None, false, Timeout::None) => {
            let Some(value) = ending.result else {
                failure::panic("a scope ended without the result of its body")
            };
            return (answer(value), ended.results);
        }
    };
    if let Some(value) = ending.result {
        world.release(value, ended.results);
    }
    reply
}
