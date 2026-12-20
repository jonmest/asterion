//! The clock of the system, in milliseconds since the start of 1970 in UTC (PRG-14).

use std::time::{SystemTime, UNIX_EPOCH};

/// The moment of the call, as the word that an `i64` uses.
#[must_use]
pub fn now() -> u64 {
    millis(SystemTime::now()).cast_unsigned()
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
