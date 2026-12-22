//! Moments as Postgres counts and writes them. It counts the microseconds since the start of 2000.

use asterion_runtime_database::Moment;

/// The milliseconds from the start of 1970 to the start of 2000.
const TO_2000: i64 = 946_684_800_000;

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
    let moment = Moment::of(millis);
    // Postgres has no year 0: the year before 1 is 1 BC.
    let (year, end) = if moment.year < 1 {
        (1 - moment.year, " BC")
    } else {
        (moment.year, "")
    };
    format!("{year:04}{}+00{end}", moment.rest)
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
