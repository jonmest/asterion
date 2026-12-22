//! The time that a call may take, as the header `grpc-timeout` says it: at most eight digits and a
//! unit.

use std::time::Duration;

/// The name of the header.
pub(crate) const HEADER: &str = "grpc-timeout";

/// The largest number that the header can have.
const MOST: u128 = 99_999_999;

/// The value of the header for a time. A time that needs more digits is written with a larger unit.
pub(crate) fn written(time: Duration) -> String {
    let millis = time.as_millis();
    if millis <= MOST {
        format!("{millis}m")
    } else {
        format!("{}S", u128::from(time.as_secs()).min(MOST))
    }
}

/// The time that the value of the header says, or `None` if it is written wrong.
pub(crate) fn read(value: &str) -> Option<Duration> {
    let unit = value.chars().next_back()?;
    let digits = value.strip_suffix(unit)?;
    if digits.is_empty() || digits.len() > 8 || !digits.bytes().all(|digit| digit.is_ascii_digit())
    {
        return None;
    }
    let count: u64 = digits.parse().ok()?;
    match unit {
        'H' => Some(Duration::from_secs(count * 3600)),
        'M' => Some(Duration::from_secs(count * 60)),
        'S' => Some(Duration::from_secs(count)),
        'm' => Some(Duration::from_millis(count)),
        'u' => Some(Duration::from_micros(count)),
        'n' => Some(Duration::from_nanos(count)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{read, written};

    // [PRG-75]
    #[test]
    fn times_are_written_and_read() {
        for millis in [0, 1, 1500, 99_999_999] {
            let time = Duration::from_millis(millis);
            assert_eq!(read(&written(time)), Some(time));
        }
        let long = Duration::from_secs(1_000_000);
        assert_eq!(written(long), "1000000S");
        assert_eq!(read("2H"), Some(Duration::from_secs(7200)));
        for wrong in ["", "S", "5", "5x", "-5S", "123456789S", "5é"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
