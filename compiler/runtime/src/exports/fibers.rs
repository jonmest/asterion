//! What compiled code calls for fibers, and `catch_panic` (MOD-30), which runs its code on one.

use asterion_runtime_fibers::rests::CannotWait;
use asterion_runtime_fibers::{fibers, rests};
use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::{caught, failure};
use asterion_runtime_tasks as tasks;
use asterion_runtime_values::text;

pub(crate) extern "C" fn ast_fiber_new() -> u64 {
    fibers::new()
}

pub(crate) extern "C" fn ast_fiber_start(
    fiber: u64,
    body: u64,
    handlers: u64,
    objects: u64,
) -> Pair {
    let results = if objects == 0 {
        fibers::Results::Numbers
    } else {
        fibers::Results::Objects
    };
    fibers::start(fiber, body, handlers, results)
}

pub(crate) extern "C" fn ast_fiber_resume(fiber: u64, value: u64, objects: u64) -> Pair {
    if objects != 0 {
        objects::retain(value);
    }
    fibers::drive(fiber, Pair { value, status: 0 })
}

pub(crate) extern "C" fn ast_fiber_suspend(fiber: u64, request: u64) -> Pair {
    fibers::put_aside(fiber, request)
}

pub(crate) extern "C" fn ast_fiber_free(fiber: u64) {
    fibers::free(fiber);
}

pub(crate) extern "C" fn ast_rests_new() -> u64 {
    rests::new()
}

pub(crate) extern "C" fn ast_rests_run(rests: u64, body: u64, handlers: u64, objects: u64) -> Pair {
    let results = if objects == 0 {
        fibers::Results::Numbers
    } else {
        fibers::Results::Objects
    };
    rests::run(rests, body, handlers, results)
}

pub(crate) extern "C" fn ast_rests_add(
    rests: u64,
    closure: u64,
    one: u64,
    two: u64,
    operation: u64,
) -> Pair {
    match rests::add(rests, closure, [one, two]) {
        Ok(()) => Pair {
            value: 0,
            status: 0,
        },
        Err(CannotWait::TooMany) => failure::raised(&rests::too_many(&text::string(operation))),
        Err(CannotWait::OutsideTheTask) => failure::raised(rests::OUTSIDE_THE_TASK),
    }
}

pub(crate) extern "C" fn ast_rests_free(rests: u64) {
    rests::free(rests);
}

pub(crate) extern "C" fn ast_rested(value: u64, signal: u64) -> Pair {
    Pair {
        value,
        status: signal,
    }
}

pub(crate) extern "C" fn ast_catch_panic(body: u64, handlers: u64, objects: u64) -> Pair {
    let defers = tasks::defers_now();
    match caught::catch(body, handlers, objects) {
        caught::Ended::Panicked(result) => {
            // The panic may have left deferred code whose end the task never saw.
            tasks::restore_defers(defers);
            result
        }
        caught::Ended::Other(result) => result,
    }
}
