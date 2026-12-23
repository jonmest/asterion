//! The `Result` values that operations of system effects give back, which compiled code turns into
//! a failure or a value.

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::{text, values};

use super::reactor::Waited;

/// `Ok(value)` for a value that is a number, such as `()` or a file.
#[must_use]
pub fn ok_number(value: u64) -> u64 {
    values::fields(0, &[value], 0)
}

/// `Ok(value)` for a value that is an object, which it takes.
#[must_use]
pub fn ok_object(value: u64) -> u64 {
    values::fields(0, &[value], 1)
}

/// `Err(error)`, which takes the error.
#[must_use]
pub fn err(error: u64) -> u64 {
    values::fields(1, &[error], 1)
}

/// A variant of a problem: without a field, or `Other` with the text of the system.
#[must_use]
pub fn problem(tag: u16, message: Option<&str>) -> u64 {
    match message {
        Some(message) => values::fields(tag, &[text::new(message)], 1),
        None => values::fields(tag, &[], 0),
    }
}

/// An error record of a path or an address and its problem, such as `FileError`.
#[must_use]
pub fn error(place: &str, problem: u64) -> u64 {
    values::fields(0, &[text::new(place), problem], 0b11)
}

/// The answer `()` of an operation that did not wait.
#[must_use]
pub fn unit() -> Pair {
    Pair {
        value: 0,
        status: 0,
    }
}

/// The answer of an operation that waited: what `make` makes of the result, or the stop signal of
/// a task that was cancelled meanwhile.
pub fn answer<T>(waited: Waited<T>, make: impl FnOnce(T) -> u64) -> Pair {
    match waited {
        Waited::Done(result) => Pair {
            value: make(result),
            status: 0,
        },
        Waited::Stopped(stop) => stop,
    }
}
