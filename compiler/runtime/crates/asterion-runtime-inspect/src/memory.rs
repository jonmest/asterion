//! Which objects live, and which code made them: `Inspect.memory()` (PRG-57).

use std::time::Duration;

use asterion_abi::{Kind as ObjectKind, Shape};
use asterion_runtime_objects::samples::{self, EVERY, Sample};
use asterion_runtime_values::bytes;

use crate::code;
use crate::profile::{Builder, Kind, Step};

/// `Inspect.memory()`: the profile of the objects that live now.
#[must_use]
pub fn memory() -> u64 {
    let mut builder = Builder::new(Kind::Memory);
    for sample in samples::all() {
        let calls = sample
            .calls
            .iter()
            .map(|after| Step::Code(after.saturating_sub(1)));
        let made = name(&sample).map(Step::Named);
        builder.add(made.into_iter().chain(calls), weight(sample.bytes));
    }
    bytes::array(&builder.finish())
}

/// What kind of object a sample is, if the place of the code that made it does not say so: an object
/// that the runtime library made. The compiler gives every other one a place of its own, whose name
/// starts with `new`.
fn name(sample: &Sample) -> Option<&'static str> {
    let made = sample.calls.first();
    let places = made.map_or_else(Vec::new, |after| code::places(after.saturating_sub(1)));
    let is_named = places
        .first()
        .is_some_and(|place| place.function.starts_with("new "));
    let kind = Shape::from_word(sample.shape).map(|shape| shape.kind);
    match kind {
        Some(ObjectKind::Text) => Some("new String"),
        Some(ObjectKind::Native) => Some("new value of the runtime library"),
        _ if is_named => None,
        Some(ObjectKind::Numbers) => Some("new Array of numbers"),
        Some(ObjectKind::Objects) => Some("new Array"),
        Some(ObjectKind::Closure) => Some("new function"),
        Some(ObjectKind::Fields) | None => Some("new object"),
    }
}

/// How many objects and bytes a sampled object of this size stands for: one of `bytes` bytes is
/// sampled with the probability `1 - e^(-bytes / EVERY)`.
fn weight(bytes: u64) -> [u64; 2] {
    let size = Duration::from_nanos(bytes).as_secs_f64() * 1e9;
    let objects = 1.0 / -(-size / f64::from(EVERY)).exp_m1();
    [whole(objects), whole(objects * size)]
}

/// The whole number nearest to one that is not negative.
fn whole(number: f64) -> u64 {
    // `Duration` is the way of the standard library from an `f64` to a whole number that says what
    // happens to numbers that do not fit.
    let nanos = Duration::try_from_secs_f64(number / 1e9).unwrap_or(Duration::MAX);
    u64::try_from(nanos.as_nanos()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::{EVERY, weight};

    // [PRG-57]
    #[test]
    fn a_small_object_stands_for_many_and_a_large_one_for_itself() {
        let [objects, bytes] = weight(64);
        assert!((8190..=8195).contains(&objects), "{objects}");
        assert!(bytes.abs_diff(u64::from(EVERY)) < 100, "{bytes}");
        assert_eq!(weight(100_000_000), [1, 100_000_000]);
    }
}
