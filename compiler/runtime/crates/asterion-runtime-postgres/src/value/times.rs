//! Moments, dates, and times of day as Postgres counts and writes them. It counts the microseconds
//! and the days since the start of 2000.

use asterion_runtime_database::{DAY, Day, Value};

/// The microseconds from the start of 1970 to the start of 2000.
const TO_2000: i64 = 946_684_800_000_000;

/// The days from the start of 1970 to the start of 2000.
const DAYS_TO_2000: i64 = 10_957;

/// The last day of a `Date` of the program, counted from the start of 1970.
const LAST_DAY: i64 = i64::MAX / DAY;

/// The value of a `timestamptz`. One that is no `Time` of the program, such as `infinity`, is its text.
pub(super) fn moment(micros: i64) -> Value {
    since_1970(micros).map_or_else(|| Value::Text(outside(micros, "+00").into()), Value::Moment)
}

/// The value of a `date`. `infinity`, and a day after the year 294247, whose moments a `Time` cannot
/// hold, are their text.
pub(super) fn day(days: i32) -> Value {
    if let Some(endless) = endless(&days, &i32::MIN, &i32::MAX) {
        return Value::Text(endless.into());
    }
    let days = i64::from(days) + DAYS_TO_2000;
    if days.abs() <= LAST_DAY {
        Value::Day(days)
    } else {
        Value::Text(day_text(days).into())
    }
}

/// The value of a `time`. 24:00, which no `TimeOfDay` is, is its text.
pub(super) fn hours(micros: i64) -> Value {
    if (0..DAY).contains(&micros) {
        Value::Hours(micros)
    } else {
        Value::Text(asterion_runtime_database::hours_text(micros).into())
    }
}

/// The value of a `timestamp`, or its text as for a `timestamptz`.
pub(super) fn shown(micros: i64) -> Value {
    match since_1970(micros) {
        Some(micros) => Value::Shown {
            day: micros.div_euclid(DAY),
            micros: micros.rem_euclid(DAY),
        },
        None => Value::Text(outside(micros, "").into()),
    }
}

/// The text of a length of time, whose months, days, and microseconds are apart.
pub(super) fn length(raw: &[u8]) -> Option<Value> {
    let (micros, rest) = raw.split_first_chunk()?;
    let (days, months) = rest.split_first_chunk()?;
    let micros = i64::from_be_bytes(*micros);
    let days = i32::from_be_bytes(*days);
    let months = i32::from_be_bytes(months.try_into().ok()?);
    let endless = endless(
        &(micros, days, months),
        &(i64::MIN, i32::MIN, i32::MIN),
        &(i64::MAX, i32::MAX, i32::MAX),
    );
    let text = || asterion_runtime_database::length_text(months, days, micros);
    Some(Value::Text(endless.unwrap_or_else(text).into()))
}

/// `infinity` or `-infinity`, if a number is the largest or the smallest of its type.
fn endless<N: PartialEq>(number: &N, least: &N, most: &N) -> Option<String> {
    if number == most {
        Some("infinity".to_owned())
    } else if number == least {
        Some("-infinity".to_owned())
    } else {
        None
    }
}

/// The text of a moment that is outside of those of the program, in microseconds since 2000.
fn outside(micros: i64, zone: &str) -> String {
    endless(&micros, &i64::MIN, &i64::MAX).unwrap_or_else(|| {
        let days = micros.div_euclid(DAY) + DAYS_TO_2000;
        written(days, Some((micros.rem_euclid(DAY), zone)))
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
    use super::{DAY, Value, day, day_text, hours, length, moment, moment_text, shown, shown_text};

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
        assert_eq!(moment(0), Value::Moment(946_684_800_000_000));
        assert_eq!(moment(1999), Value::Moment(946_684_800_001_999));
        assert_eq!(moment(-1), Value::Moment(946_684_799_999_999));
    }

    // [PRG-216]
    #[test]
    fn what_no_type_of_the_program_holds_is_text() {
        let text = |text: &str| Value::Text(text.into());
        assert_eq!(moment(i64::MAX), text("infinity"));
        assert_eq!(moment(i64::MIN), text("-infinity"));
        assert_eq!(shown(i64::MAX), text("infinity"));
        assert_eq!(
            moment(i64::MAX - 1),
            text("294277-01-09 04:00:54.775806+00")
        );
        assert_eq!(day(i32::MIN), text("-infinity"));
        assert_eq!(day(i32::MAX), text("infinity"));
        assert_eq!(day(106_741_035), text("294247-01-11"));
        assert_eq!(hours(DAY), text("24:00:00"));
        let raw = |micros: i64, days: i32, months: i32| {
            let mut raw = micros.to_be_bytes().to_vec();
            raw.extend(days.to_be_bytes());
            raw.extend(months.to_be_bytes());
            raw
        };
        assert_eq!(length(&raw(1_000_000, 0, 1)), Some(text("1 mon 00:00:01")));
        let endless = raw(i64::MAX, i32::MAX, i32::MAX);
        assert_eq!(length(&endless), Some(text("infinity")));
        assert_eq!(length(&[0; 15]), None);
    }

    // [PRG-28]
    #[test]
    fn dates_and_times_without_a_zone_go_both_ways() {
        assert_eq!(day(9852), Value::Day(20_809));
        assert_eq!(day_text(20_809), "2026-12-22");
        assert_eq!(day_text(-719_529), "0002-12-31 BC");
        assert_eq!(day(106_741_034), Value::Day(106_751_991));
        assert_eq!(hours(1999), Value::Hours(1999));
        let last = Value::Shown {
            day: 10_956,
            micros: DAY - 1,
        };
        assert_eq!(shown(-1), last);
        assert_eq!(shown_text(20_809, 250_000), "2026-12-22 00:00:00.250");
    }
}
