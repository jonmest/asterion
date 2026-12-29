//! How often a server says the same.

use std::time::{Duration, Instant};

/// How long the same is not said again.
const QUIET: Duration = Duration::from_secs(60);

/// Whether something can be said again at `now`, which is then the last time that it was.
pub fn is_due(last: &mut Option<Instant>, now: Instant) -> bool {
    let is_due = last.is_none_or(|last| now.saturating_duration_since(last) >= QUIET);
    if is_due {
        *last = Some(now);
    }
    is_due
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    // [PRG-182]
    #[test]
    fn the_same_is_said_once_in_a_minute() {
        let start = Instant::now();
        let mut last = None;
        let said = [0, 1, 59, 60, 61, 125]
            .map(|seconds| super::is_due(&mut last, start + Duration::from_secs(seconds)));
        assert_eq!(said, [true, false, false, true, false, true]);
    }
}
