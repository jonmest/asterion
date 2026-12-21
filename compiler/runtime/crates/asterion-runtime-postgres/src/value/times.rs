//! Moments as Postgres counts and writes them. It counts the microseconds since the start of 2000.

/// The milliseconds from the start of 1970 to the start of 2000.
const TO_2000: i64 = 946_684_800_000;

const DAY: i64 = 86_400_000;

/// The milliseconds since 1970 of the microseconds of Postgres, rounded down, or `None` for
/// `infinity` and `-infinity`, which are no moments.
pub(crate) fn from_postgres(micros: i64) -> Option<i64> {
    if micros == i64::MAX || micros == i64::MIN {
        return None;
    }
    micros.div_euclid(1000).checked_add(TO_2000)
}

/// The text of a moment for Postgres, such as `2026-12-21 09:30:00.250+00`.
pub(crate) fn text(millis: i64) -> String {
    let days = millis.div_euclid(DAY);
    let rest = millis.rem_euclid(DAY);
    let (year, month, day) = date(days);
    // Postgres has no year 0: the year before 1 is 1 BC.
    let (year, end) = if year < 1 {
        (1 - year, " BC")
    } else {
        (year, "")
    };
    let seconds = rest / 1000;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}+00{end}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        rest % 1000,
    )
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
    use super::{from_postgres, text};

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
}
