//! Moments as databases write them.

const DAY: i64 = 86_400_000;

/// A moment in UTC, in two parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    /// The year. The one before 1 is 0.
    pub year: i64,
    /// The rest, such as `-12-21 09:30:00.250`.
    pub rest: String,
}

impl Moment {
    /// The moment this many milliseconds after the start of 1970.
    #[must_use]
    pub fn of(millis: i64) -> Moment {
        let rest = millis.rem_euclid(DAY);
        let (year, month, day) = date(millis.div_euclid(DAY));
        let seconds = rest / 1000;
        Moment {
            year,
            rest: format!(
                "-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60,
                rest % 1000,
            ),
        }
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
