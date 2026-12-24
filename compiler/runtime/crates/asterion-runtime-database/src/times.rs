//! Days and times of day as databases write them.

/// The microseconds of a day.
pub const DAY: i64 = 86_400_000_000;

/// A day of the Gregorian calendar, in two parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    /// The year. The one before 1 is 0.
    pub year: i64,
    /// The month and the day, such as `-12-21`.
    pub rest: String,
}

impl Day {
    /// The day this many days after the start of 1970.
    #[must_use]
    pub fn of(days: i64) -> Day {
        let (year, month, day) = date(days);
        Day {
            year,
            rest: format!("-{month:02}-{day:02}"),
        }
    }
}

/// The text of a time of day, given in microseconds since midnight: `09:30:00`, or `09:30:00.250` and
/// `09:30:00.250125` if there is something smaller than a second or a millisecond. Such texts have the
/// order of their times, and that of a whole second is what `current_timestamp` of `SQLite` gives.
#[must_use]
pub fn hours_text(micros: i64) -> String {
    let seconds = micros / 1_000_000;
    let whole = format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
    );
    let rest = micros % 1_000_000;
    if rest == 0 {
        whole
    } else if rest % 1000 == 0 {
        format!("{whole}.{:03}", rest / 1000)
    } else {
        format!("{whole}.{rest:06}")
    }
}

/// The text of an `interval` as Postgres writes it if nobody changes that: `1 mon 2 days 03:00:00`. Its
/// parts are apart, because neither a month nor a day always has the same length.
#[must_use]
pub fn length_text(months: i32, days: i32, micros: i64) -> String {
    let mut parts = Vec::new();
    let mut is_negative = false;
    let mut add = |count: i32, one: &str| {
        if count != 0 {
            // A part after a negative one says that it is not.
            let sign = if is_negative && count > 0 { "+" } else { "" };
            let end = if count == 1 { "" } else { "s" };
            parts.push(format!("{sign}{count} {one}{end}"));
            is_negative = count < 0;
        }
    };
    add(months / 12, "year");
    add(months % 12, "mon");
    add(days, "day");
    if micros != 0 || parts.is_empty() {
        let sign = match (micros < 0, is_negative) {
            (true, _) => "-",
            (false, true) => "+",
            (false, false) => "",
        };
        let whole = micros.unsigned_abs();
        let seconds = whole / 1_000_000;
        let rest = match whole % 1_000_000 {
            0 => String::new(),
            rest => format!(".{rest:06}").trim_end_matches('0').to_owned(),
        };
        parts.push(format!(
            "{sign}{:02}:{:02}:{:02}{rest}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        ));
    }
    parts.join(" ")
}

/// The year, month, and day of the Gregorian calendar, this many days after the start of 1970.
/// The year begins in March here, so that the day that leap years add is its last one.
fn date(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::{DAY, length_text};

    // [PRG-216]
    #[test]
    fn lengths_of_time_are_written_as_postgres_does() {
        assert_eq!(length_text(0, 0, 0), "00:00:00");
        assert_eq!(length_text(14, 1, 0), "1 year 2 mons 1 day");
        assert_eq!(length_text(-1, 3, 1_500_000), "-1 mons +3 days 00:00:01.5");
        assert_eq!(length_text(0, -2, 1), "-2 days +00:00:00.000001");
        assert_eq!(length_text(0, 0, -90 * 60_000_000), "-01:30:00");
        assert_eq!(length_text(0, 0, 5 * DAY), "120:00:00");
    }
}
