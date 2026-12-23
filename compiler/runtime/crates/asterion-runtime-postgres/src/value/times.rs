//! Moments, dates, and times of day as Postgres counts and writes them. It counts the microseconds
//! and the days since the start of 2000.

use asterion_runtime_database::{DAY, Day, Value};

/// The microseconds from the start of 1970 to the start of 2000.
const TO_2000: i64 = 946_684_800_000_000;

/// The days from the start of 1970 to the start of 2000.
const DAYS_TO_2000: i64 = 10_957;

/// The last day of a `Date` of the program, counted from the start of 1970.
const LAST_DAY: i64 = i64::MAX / DAY;

/// The value of a `timestamptz`, or `None` for `infinity` and `-infinity`, which are no moments.
pub(super) fn moment(micros: i64) -> Option<Value> {
    since_1970(micros).map(Value::Moment)
}

/// The value of a `date`, or `None` for `infinity` and `-infinity`, which are no days, and for one after
/// the year 294247, whose moments a `Time` cannot hold.
pub(super) fn day(days: i32) -> Option<Value> {
    let days = i64::from(days) + DAYS_TO_2000;
    (days.abs() <= LAST_DAY).then_some(Value::Day(days))
}

/// The value of a `time`, or `None` for 24:00, which Asterion has not.
pub(super) fn hours(micros: i64) -> Option<Value> {
    (0..DAY).contains(&micros).then_some(Value::Hours(micros))
}

/// The value of a `timestamp`, or `None` for `infinity` and `-infinity`.
pub(super) fn shown(micros: i64) -> Option<Value> {
    let micros = since_1970(micros)?;
    Some(Value::Shown {
        day: micros.div_euclid(DAY),
        micros: micros.rem_euclid(DAY),
    })
}

fn since_1970(micros: i64) -> Option<i64> {
    if micros == i64::MIN {
        return None;
    }
    // The largest number, which is `infinity`, is too large for this.
    micros.checked_add(TO_2000)
}

/// The text of a moment for Postgres, such as `2026-12-21 09:30:00.250+00`.
pub(super) fn moment_text(micros: i64) -> String {
    written(
        micros.div_euclid(DAY),
        Some((micros.rem_euclid(DAY), "+00")),
    )
}

/// The text of a date for Postgres, such as `2026-12-21`.
pub(super) fn day_text(day: i64) -> String {
    written(day, None)
}

/// The text of a date and a time of day for Postgres, such as `2026-12-21 09:30:00.250`.
pub(super) fn shown_text(day: i64, micros: i64) -> String {
    written(day, Some((micros, "")))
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
    let time = time.map_or_else(String::new, |(micros, zone)| {
        format!(" {}{zone}", asterion_runtime_database::hours_text(micros))
    });
    format!("{year:04}{}{time}{end}", day.rest)
}

#[cfg(test)]
mod tests {
    use super::{DAY, Value, day, day_text, hours, moment, moment_text, shown, shown_text};

    // [PRG-28]
    #[test]
    fn moments_are_written_as_postgres_reads_them() {
        assert_eq!(moment_text(0), "1970-01-01 00:00:00+00");
        assert_eq!(moment_text(-1), "1969-12-31 23:59:59.999999+00");
        assert_eq!(moment_text(-1000), "1969-12-31 23:59:59.999+00");
        assert_eq!(moment_text(951_782_400_000_000), "2000-02-29 00:00:00+00");
        assert_eq!(
            moment_text(1_798_104_600_250_125),
            "2026-12-24 09:30:00.250125+00"
        );
        assert_eq!(
            moment_text(-62_135_596_800_001_000),
            "0001-12-31 23:59:59.999+00 BC"
        );
    }

    // [PRG-125]
    #[test]
    fn moments_of_postgres_keep_their_microseconds() {
        assert_eq!(moment(0), Some(Value::Moment(946_684_800_000_000)));
        assert_eq!(moment(1999), Some(Value::Moment(946_684_800_001_999)));
        assert_eq!(moment(-1), Some(Value::Moment(946_684_799_999_999)));
        assert_eq!(moment(i64::MAX), None);
        assert_eq!(moment(i64::MIN), None);
    }

    // [PRG-28]
    #[test]
    fn dates_and_times_without_a_zone_go_both_ways() {
        assert_eq!(day(9852), Some(Value::Day(20_809)));
        assert_eq!(day_text(20_809), "2026-12-22");
        assert_eq!(day_text(-719_529), "0002-12-31 BC");
        assert_eq!(day(i32::MIN), None);
        assert_eq!(day(i32::MAX), None);
        assert_eq!(day(106_741_034), Some(Value::Day(106_751_991)));
        assert_eq!(day(106_741_035), None);
        assert_eq!(hours(1999), Some(Value::Hours(1999)));
        assert_eq!(hours(DAY), None);
        let last = Value::Shown {
            day: 10_956,
            micros: DAY - 1,
        };
        assert_eq!(shown(-1), Some(last));
        assert_eq!(shown(i64::MAX), None);
        assert_eq!(shown_text(20_809, 250_000), "2026-12-22 00:00:00.250");
    }
}
