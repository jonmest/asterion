//! The Gregorian calendar, written once more to compare with that of the library.

/// A year, a month from 1, and a day from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Day {
    pub(super) year: i64,
    pub(super) month: i64,
    pub(super) of_month: i64,
}

pub(super) fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub(super) fn length(year: i64, month: i64) -> i64 {
    match month {
        2 => 28 + i64::from(is_leap(year)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The days from the start of 1970 to the start of a year.
fn start_of(year: i64) -> i64 {
    let before = year - 1;
    365 * (year - 1970) + before.div_euclid(4) - before.div_euclid(100) + before.div_euclid(400)
        - 477
}

impl Day {
    pub(super) fn since_1970(self) -> i64 {
        let months = (1..self.month).map(|month| length(self.year, month));
        start_of(self.year) + months.sum::<i64>() + self.of_month - 1
    }

    pub(super) fn from_1970(days: i64) -> Self {
        // A year that is not after the right one.
        let mut year = 1970 + days.div_euclid(if days < 0 { 365 } else { 366 });
        while start_of(year + 1) <= days {
            year += 1;
        }
        let mut left = days - start_of(year);
        let mut month = 1;
        while left >= length(year, month) {
            left -= length(year, month);
            month += 1;
        }
        Self {
            year,
            month,
            of_month: left + 1,
        }
    }

    /// The day as many months later, or the last one of that month if it is shorter.
    pub(super) fn plus_months(self, count: i64) -> Self {
        let months = self.year * 12 + self.month - 1 + count;
        let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
        Self {
            year,
            month,
            of_month: self.of_month.min(length(year, month)),
        }
    }

    /// The day of the week, from 0 for Monday.
    pub(super) fn weekday(self) -> usize {
        usize::try_from((self.since_1970() + 3).rem_euclid(7)).unwrap()
    }

    /// The year and the number of the week of ISO 8601: that of its Thursday.
    pub(super) fn week(self) -> (i64, i64) {
        let weekday = i64::try_from(self.weekday()).unwrap();
        let thursday = self.since_1970() - weekday + 3;
        let year = Self::from_1970(thursday).year;
        (year, (thursday - start_of(year)) / 7 + 1)
    }

    /// The text of ISO 8601.
    pub(super) fn text(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.of_month)
    }
}

#[test]
fn the_calendar_is_right() {
    let day = |year, month, of_month| Day {
        year,
        month,
        of_month,
    };
    assert_eq!(day(1970, 1, 1).since_1970(), 0);
    assert_eq!(day(2000, 3, 1).since_1970(), 11017);
    assert_eq!(day(1, 1, 1).since_1970(), -719_162);
    for days in (-719_162..2_932_896).step_by(997) {
        assert_eq!(Day::from_1970(days).since_1970(), days);
    }
    assert_eq!(day(2026, 12, 23).weekday(), 2);
    assert_eq!(day(2024, 12, 30).week(), (2025, 1));
    assert_eq!(day(2021, 1, 3).week(), (2020, 53));
}
