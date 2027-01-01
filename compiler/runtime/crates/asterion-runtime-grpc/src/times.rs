//! The time that a call may take, as the header `grpc-timeout` says it: at most eight digits and a
//! unit.

use std::time::Duration;

use http::HeaderValue;

/// The name of the header.
pub(crate) const HEADER: &str = "grpc-timeout";

/// The largest number that the header can have.
const MOST: u128 = 99_999_999;

/// The room for the digits of a time and its unit.
const ROOM: usize = 24;

/// The digits of a time and its unit at the end of `buffer`.
fn formatted(time: Duration, buffer: &mut [u8; ROOM]) -> &[u8] {
    let millis = time.as_millis();
    let (mut count, unit) = if millis <= MOST {
        (millis, b'm')
    } else {
        (u128::from(time.as_secs()).min(MOST), b'S')
    };
    let mut at = ROOM;
    at -= 1;
    buffer[at] = unit;
    if count == 0 {
        at -= 1;
        buffer[at] = b'0';
    }
    while count > 0 {
        let digit = u8::try_from(count % 10).unwrap_or(0);
        at -= 1;
        buffer[at] = b'0' + digit;
        count /= 10;
    }
    buffer.split_at(at).1
}

/// The value of the header for a time. A time that needs more digits is written with a larger unit.
#[cfg(test)]
pub(crate) fn written(time: Duration) -> String {
    let mut buffer = [0; ROOM];
    String::from_utf8_lossy(formatted(time, &mut buffer)).into_owned()
}

/// The value of the header for a time, without a text in between.
pub(crate) fn header(time: Duration) -> Option<HeaderValue> {
    let mut buffer = [0; ROOM];
    HeaderValue::from_bytes(formatted(time, &mut buffer)).ok()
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

    use super::{header, read, written};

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

    // [PRG-75]
    #[test]
    fn the_header_for_a_time_has_the_same_bytes_as_its_text() {
        for time in [
            Duration::from_millis(0),
            Duration::from_millis(1),
            Duration::from_millis(1500),
            Duration::from_secs(1_000_000),
        ] {
            let value = header(time).expect("a header value");
            assert_eq!(value.to_str().ok(), Some(written(time).as_str()));
        }
    }
}
