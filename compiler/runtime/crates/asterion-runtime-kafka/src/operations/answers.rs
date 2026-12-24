//! What operations give back to the program.

use std::time::Duration;

use asterion_runtime_io::reactor::Waited;
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;

use crate::problems::Problem;

/// The answer of an operation that can fail.
pub(super) fn answer<T>(waited: Waited<Result<T, Problem>>, make: impl FnOnce(T) -> u64) -> Pair {
    results::answer(waited, |result| match result {
        Ok(value) => make(value),
        Err(problem) => problem.failure(),
    })
}

/// An operation that gives this back at once.
pub(super) const fn value(value: u64) -> Pair {
    Pair { value, status: 0 }
}

pub(super) fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}
