//! Moments, dates, and times of day as Postgres counts and writes them. It counts the microseconds
//! and the days since the start of 2000.

use asterion_runtime_database::{DAY, Day, Value};

/// The milliseconds from the start of 1970 to the start of 2000.
const TO_2000: i64 = 946_684_800_000;

/// The days from the start of 1970 to the start of 2000.
const DAYS_TO_2000: i64 = 10_957;

/// The milliseconds since 1970 of the microseconds of Postgres, rounded down, or `None` for
/// `infinity` and `-infinity`, which are no moments.
pub(crate) fn from_postgres(micros: i64) -> Option<i64> {
    if micros == i64::MAX || micros == i64::MIN {
        return None;
    }
    micros.div_euclid(1000).checked_add(TO_2000)
}

/// The value of a `date`, or `None` for `infinity` and `-infinity`, which are no days.
pub(crate) fn day_from_postgres(days: i32) -> Option<Value> {
    let is_day = days != i32::MAX && days != i32::MIN;
    is_day.then(|| Value::Day(i64::from(days) + DAYS_TO_2000))
}

/// The value of a `time`, rounded down to milliseconds, or `None` for 24:00, which Asterion has
/// not.
pub(crate) fn hours_from_postgres(micros: i64) -> Option<Value> {
    let millis = micros.div_euclid(1000);
    (0..DAY).contains(&millis).then_some(Value::Hours(millis))
}

/// The value of a `timestamp`, rounded down to milliseconds, or `None` for `infinity`.
pub(crate) fn shown_from_postgres(micros: i64) -> Option<Value> {
    let millis = from_postgres(micros)?;
    Some(Value::Shown {
        day: millis.div_euclid(DAY),
        millis: millis.rem_euclid(DAY),
    })
}

/// The text of a moment for Postgres, such as `2026-12-21 09:30:00.250+00`.
pub(crate) fn text(millis: i64) -> String {
    written(
        millis.div_euclid(DAY),
        Some((millis.rem_euclid(DAY), "+00")),
    )
}

/// The text of a date for Postgres, such as `2026-12-21`.
pub(crate) fn day_text(day: i64) -> String {
    written(day, None)
}

/// The text of a date and a time of day for Postgres, such as `2026-12-21 09:30:00.250`.
pub(crate) fn shown_text(day: i64, millis: i64) -> String {
    written(day, Some((millis, "")))
}

/// A date, and after it a time of day with its zone if there is one.
fn written(days: i64, time: Option<(i64, &str)>) -> String {
    let day = Day::of(days);
    // Postgres has no year 0: the year before 1 is 1 BC.
    let (year, end) = if day.year < 1 {
        (1 - day.year, " BC")
    } else {
        (day.year, "")
    };
    let time = time.map_or_else(String::new, |(millis, zone)| {
        format!(" {}{zone}", asterion_runtime_database::hours_text(millis))
    });
    format!("{year:04}{}{time}{end}", day.rest)
}

#[cfg(test)]
mod tests {
    use super::{
        Value, day_from_postgres, day_text, from_postgres, hours_from_postgres,
        shown_from_postgres, shown_text, text,
    };

    // [PRG-28]
    #[test]
    fn moments_are_written_as_postgres_reads_them() {
        assert_eq!(text(0), "1970-01-01 00:00:00.000+00");
        assert_eq!(text(-1), "1969-12-31 23:59:59.999+00");
        assert_eq!(text(951_782_400_000), "2000-02-29 00:00:00.000+00");
        assert_eq!(text(1_798_104_600_250), "2026-12-24 09:30:00.250+00");
        assert_eq!(text(-62_135_596_800_001), "0001-12-31 23:59:59.999+00 BC");
    }

    // [PRG-28]
    #[test]
    fn moments_of_postgres_are_rounded_down_to_milliseconds() {
        assert_eq!(from_postgres(0), Some(946_684_800_000));
        assert_eq!(from_postgres(1999), Some(946_684_800_001));
        assert_eq!(from_postgres(-1), Some(946_684_799_999));
        assert_eq!(from_postgres(i64::MAX), None);
    }

    // [PRG-28]
    #[test]
    fn dates_and_times_without_a_zone_go_both_ways() {
        assert_eq!(day_from_postgres(9852), Some(Value::Day(20_809)));
        assert_eq!(day_text(20_809), "2026-12-22");
        assert_eq!(day_text(-719_529), "0002-12-31 BC");
        assert_eq!(day_from_postgres(i32::MIN), None);
        assert_eq!(hours_from_postgres(1999), Some(Value::Hours(1)));
        assert_eq!(hours_from_postgres(86_400_000_000), None);
        let shown = Value::Shown {
            day: 10_956,
            millis: 86_399_999,
        };
        assert_eq!(shown_from_postgres(-1), Some(shown));
        assert_eq!(shown_from_postgres(i64::MAX), None);
        assert_eq!(shown_text(20_809, 250), "2026-12-22 00:00:00.250");
    }
}
