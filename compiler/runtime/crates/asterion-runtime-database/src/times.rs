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
