//! The clock of the system, in milliseconds since the start of 1970 in UTC, and one that never goes
//! back (PRG-14).

use std::sync::LazyLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// When the program first asked for the time that passed.
static FIRST: LazyLock<Instant> = LazyLock::new(Instant::now);

/// The moment of the call, as the word that an `i64` uses.
#[must_use]
pub fn now() -> u64 {
    millis(SystemTime::now()).cast_unsigned()
}

/// The nanoseconds since the first call, as the word that an `i64` uses.
#[must_use]
pub fn elapsed_nanos() -> u64 {
    let elapsed = i64::try_from(FIRST.elapsed().as_nanos());
    elapsed.unwrap_or(i64::MAX).cast_unsigned()
}

/// The milliseconds from the start of 1970 to a moment, which is negative before it.
fn millis(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX),
        Err(error) => {
            let before = i64::try_from(error.duration().as_millis()).unwrap_or(i64::MAX);
            before.saturating_neg()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::millis;

    #[test]
    fn moments_become_milliseconds_on_both_sides_of_the_start() {
        let after = UNIX_EPOCH + Duration::from_millis(1234);
        assert_eq!(millis(after), 1234);
        let before = UNIX_EPOCH - Duration::from_millis(5);
        assert_eq!(millis(before), -5);
    }
}
