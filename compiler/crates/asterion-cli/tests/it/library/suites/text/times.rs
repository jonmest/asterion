//! Moments, dates, and times of day: the rules of RFC 3339 and RFC 9110, and values by chance that a
//! small calendar of our own knows as well.

use super::calendar::{self, Day};
use crate::library::suites::cases::{Case, Right};
use crate::library::suites::chance::Chance;
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn suite() -> Suite {
    let mut cases = right_moments();
    cases.extend(wrong_moments());
    cases.extend(headers());
    cases.extend(others());
    let mut chance = Chance::new(11);
    for index in 0..1000 {
        cases.extend(by_chance(index, &mut chance));
    }
    Suite {
        name: "times",
        in_pages: true,
        cases,
    }
}

fn text(number: i64) -> Right {
    Right::Text(number.to_string())
}

/// The microseconds since 1970.
fn micros(day: Day, hour: i64, minute: i64, second: i64) -> i64 {
    (((day.since_1970() * 24 + hour) * 60 + minute) * 60 + second) * 1_000_000
}

/// Moments of RFC 3339. The first five are its examples.
fn right_moments() -> Vec<Case> {
    let texts = [
        ("1985-04-12T23:20:50.52Z", 482_196_050_520_000),
        ("1996-12-19T16:39:57-08:00", 851_042_397_000_000),
        ("1990-12-31T23:59:60Z", 662_688_000_000_000),
        ("1990-12-31T15:59:60-08:00", 662_688_000_000_000),
        ("1937-01-01T12:00:27.87+00:20", -1_041_337_172_130_000),
        ("1970-01-01T00:00:00Z", 0),
        ("1970-01-01t00:00:00z", 0),
        ("1970-01-01T00:00:00-00:00", 0),
        ("1970-01-01T00:00:00.1Z", 100_000),
        ("1970-01-01T00:00:00.001999999999999999999999Z", 1999),
        ("1969-12-31T23:59:59.999000Z", -1_000),
        ("1970-01-01T00:00:00+23:59", -86_340_000_000),
        ("2000-02-29T00:00:00Z", 951_782_400_000_000),
        ("0001-01-01T00:00:00Z", -62_135_596_800_000_000),
        ("0000-01-01T00:00:00Z", -62_167_219_200_000_000),
        ("9999-12-31T23:59:59.999000Z", 253_402_300_799_999_000),
    ];
    let cases = texts.map(|(moment, right)| {
        let fields: [&[u8]; 2] = [b"moment", moment.as_bytes()];
        Case::new(format!("moment {moment}"), &fields, text(right))
    });
    cases.into()
}

fn wrong_moments() -> Vec<Case> {
    let texts = [
        "",
        "Z",
        "2020-01-01",
        "2020-01-01T00:00:00",
        "2020-01-01T00:00Z",
        "2020-01-01T00Z",
        "2020-13-01T00:00:00Z",
        "2020-00-01T00:00:00Z",
        "2020-01-32T00:00:00Z",
        "2020-01-00T00:00:00Z",
        "2020-04-31T00:00:00Z",
        "2020-02-30T00:00:00Z",
        "2021-02-29T00:00:00Z",
        "1900-02-29T00:00:00Z",
        "2020-01-01T24:00:00Z",
        "2020-01-01T00:60:00Z",
        "2020-01-01T00:00:61Z",
        "2020-01-01T00:00:00+24:00",
        "2020-01-01T00:00:00+08:60",
        "2020-01-01T00:00:00+0800",
        "2020-01-01T00:00:00+08",
        "2020-01-01T00:00:00+8:00",
        "2020-01-01T00:00:00.Z",
        "2020-01-01T00:00:00,5Z",
        "2020-1-01T00:00:00Z",
        "2020-01-1T00:00:00Z",
        "20-01-01T00:00:00Z",
        "12020-01-01T00:00:00Z",
        "+2020-01-01T00:00:00Z",
        "-2020-01-01T00:00:00Z",
        "20200101T000000Z",
        "2020-W01-1T00:00:00Z",
        "2020-001T00:00:00Z",
        "2020/01/01T00:00:00Z",
        " 2020-01-01T00:00:00Z",
        "2020-01-01T00:00:00Z ",
        "2020-01-01T00:00:00Z\n",
        "2020-01-01T00:00:00ZZ",
        "2020-01-01T00:00:00Z+01:00",
        "2020-01-01T00:00:00 Z",
        "2020-01-01T00:00:00\u{2212}08:00",
        "\u{ff12}020-01-01T00:00:00Z",
        "2020-01-01T-1:00:00Z",
        "2020-01-01T00:00:00UTC",
        "2020-01-01T00:00:00+ab:cd",
        "2020-01-01T0x:00:00Z",
    ];
    let cases = texts.map(|text| {
        let fields: [&[u8]; 2] = [b"moment", text.as_bytes()];
        Case::new(format!("moment {text:?} is wrong"), &fields, Right::Refused)
    });
    cases.into()
}

/// Dates in the headers of HTTP: a program that reads them has to take all three forms (RFC 9110,
/// part 5.6.7).
fn headers() -> Vec<Case> {
    let moment = 784_111_777_000_000;
    let texts = [
        ("Sun, 06 Nov 1994 08:49:37 GMT", text(moment)),
        ("Sunday, 06-Nov-94 08:49:37 GMT", text(moment)),
        ("Sun Nov  6 08:49:37 1994", text(moment)),
        ("Sun, 06 Nov 1994 08:49:37", Right::Refused),
        ("Sun, 06 Nov 1994 08:49:37 PST", Right::Refused),
        ("Sun, 6 Nov 1994 08:49:37 GMT", Right::Refused),
        ("Sun, 06 nov 1994 08:49:37 GMT", Right::Refused),
        ("Sun, 31 Feb 1994 08:49:37 GMT", Right::Refused),
        ("Mon, 06 Nov 1994 08:49:37 GMT", Right::Either),
    ];
    let cases = texts.map(|(header, right)| {
        Case::new(
            format!("http {header}"),
            &[b"http", header.as_bytes()],
            right,
        )
    });
    cases.into()
}

/// Times of day and dates alone.
fn others() -> Vec<Case> {
    let times = [
        ("00:00", Some(0)),
        ("09:30", Some(34_200_000_000)),
        ("23:59:59", Some(86_399_000_000)),
        ("09:30:00.25", Some(34_200_250_000)),
        ("24:00", None),
        ("23:60", None),
        ("23:59:60", None),
        ("9:30", None),
        ("09:30Z", None),
        ("09:30+01:00", None),
        ("0930", None),
        ("09", None),
        ("-1:00", None),
        ("09:30 ", None),
        ("", None),
    ];
    let times = times.map(|(time, right)| {
        let right = right.map_or(Right::Refused, text);
        let fields: [&[u8]; 2] = [b"time of day", time.as_bytes()];
        Case::new(format!("time of day {time:?}"), &fields, right)
    });
    let dates = [
        "2021-02-29",
        "2020-00-10",
        "2020-10-00",
        "2020-13-10",
        "2020-1-10",
        "20-01-10",
        "20201010",
        "2020-10-10 ",
        "2020-10-10T",
        "2020-10",
        "12020-10-10",
        "",
        "\u{661}020-10-10",
    ];
    let dates = dates.map(|date| {
        let fields: [&[u8]; 2] = [b"date", date.as_bytes()];
        Case::new(format!("date {date:?} is wrong"), &fields, Right::Refused)
    });
    times.into_iter().chain(dates).collect()
}

/// A moment of the years 1 to 9999.
struct Moment {
    day: Day,
    hour: i64,
    minute: i64,
    second: i64,
}

impl Moment {
    /// One of the `years` years from `first` on.
    fn by_chance(first: i64, years: i64, number: &mut impl FnMut(i64) -> i64) -> Self {
        let year = first + number(years);
        let month = 1 + number(12);
        let last = calendar::length(year, month);
        let of_month = if number(4) == 0 {
            last
        } else {
            1 + number(last)
        };
        Self {
            day: Day {
                year,
                month,
                of_month,
            },
            hour: number(24),
            minute: number(60),
            second: number(60),
        }
    }

    fn clock(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }

    /// The form that the headers of HTTP have.
    fn header(&self) -> String {
        let day = self.day;
        let weekday: String = WEEKDAYS[day.weekday()].chars().take(3).collect();
        let month = MONTHS[usize::try_from(day.month - 1).unwrap()];
        let clock = self.clock();
        let (of_month, year) = (day.of_month, day.year);
        format!("{weekday}, {of_month:02} {month} {year:04} {clock} GMT")
    }
}

/// Reading and writing a moment, and what the calendar says of its day.
fn by_chance(index: usize, chance: &mut Chance) -> Vec<Case> {
    let mut number = |end: i64| i64::try_from(chance.below(usize::try_from(end).unwrap())).unwrap();
    let (first, years) = if index.is_multiple_of(2) {
        (1, 9999)
    } else {
        (1950, 150)
    };
    let moment = Moment::by_chance(first, years, &mut number);
    let day = moment.day;
    let (date, clock, header) = (day.text(), moment.clock(), moment.header());
    let utc = micros(day, moment.hour, moment.minute, moment.second);
    let (fraction, ahead) = (number(1_000_000), number(48 * 30) - 24 * 30);
    let sign = if ahead < 0 { '-' } else { '+' };
    let zone = format!("{sign}{:02}:{:02}", ahead.abs() / 60, ahead.abs() % 60);
    let written = format!("{date}T{clock}.{fraction:06}{zone}");
    let (year, week) = day.week();
    let weekday = WEEKDAYS[day.weekday()];
    let about = format!("{date} {} {weekday} {year} {week}", day.since_1970());
    let (months, days) = (number(600) - 300, number(100_000) - 50_000);
    let moved = |day: Day| match day.year {
        1..=9999 => Right::Text(day.text()),
        _ => Right::Either,
    };
    let after = Day::from_1970(day.since_1970() + days);
    let start = utc.to_string();
    let case = |operation: &str, text: &str, count: i64, right| {
        let count = count.to_string();
        let fields = [operation.as_bytes(), text.as_bytes(), count.as_bytes()];
        let name = format!("by chance {index} {operation} {text} {count}");
        Case::new(name, &fields, right)
    };
    let in_utc = Right::Text(format!("{date}T{clock}.000000Z"));
    vec![
        case(
            "moment",
            &written,
            0,
            text(utc + fraction - ahead * 60_000_000),
        ),
        case("moment written", &start, 0, in_utc),
        case("http", &header, 0, text(utc)),
        case("http written", &start, 0, Right::Text(header.clone())),
        case("date", &date, 0, Right::Text(about)),
        case("months", &date, months, moved(day.plus_months(months))),
        case("days", &date, days, moved(after)),
    ]
}

#[test]
fn times_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn times_in_a_page() {
    report::check(&suite(), Target::Browser);
}
