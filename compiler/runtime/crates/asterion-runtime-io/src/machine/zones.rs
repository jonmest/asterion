//! Time zones, from the database of the IANA that `jiff-tzdb` holds in the form `TZif` of RFC
//! 9636 (PRG-58, decision 0046).
//!
//! The data of a zone is a list of moments at which its offset changed, and a rule for all moments
//! after the last one, such as `CET-1CEST,M3.5.0,M10.5.0/3`.

use asterion_runtime_values::{text, values};

const HOUR: i64 = 3600;
const DAY: i64 = 86_400;

/// Whether the database has a zone with the name `name`, written in this way.
#[must_use]
pub fn is_known(name: u64) -> bool {
    data(name).is_some()
}

/// Whether the database has a zone with this name.
pub(super) fn has(name: &str) -> bool {
    data_of(name).is_some()
}

/// The seconds that the zone `name` is ahead of UTC, `seconds` after the start of 1970, or zero for
/// a zone that is not in the database.
#[must_use]
pub fn offset(name: u64, seconds: i64) -> i64 {
    data(name)
        .and_then(|data| offset_at(data, seconds))
        .unwrap_or(0)
}

/// The names of all zones in their order, as an `Array[String]`.
#[must_use]
pub fn names() -> u64 {
    let mut names: Vec<&str> = jiff_tzdb::available().collect();
    names.sort_unstable();
    let names: Vec<u64> = names.into_iter().map(text::new).collect();
    values::object_array(&names)
}

/// The data of a zone. The database finds a name in any letters, and here only its own counts.
fn data(name: u64) -> Option<&'static [u8]> {
    data_of(str::from_utf8(text::bytes(name)).ok()?)
}

fn data_of(name: &str) -> Option<&'static [u8]> {
    let (found, data) = jiff_tzdb::get(name)?;
    (found == name).then_some(data)
}

/// The parts of the data that say when which offset holds.
struct Zone<'data> {
    /// The moments of the changes, 8 bytes for each.
    moments: &'data [[u8; 8]],
    /// The kind of time after each change.
    kinds_after: &'data [u8],
    /// The kinds of time: 4 bytes with the offset and 2 more for each.
    kinds: &'data [[u8; 6]],
    /// The rule for the time after the last change, which is empty if nothing changes then.
    rule: &'data str,
}

impl Zone<'_> {
    fn offset_of(&self, kind: u8) -> Option<i64> {
        let [first, second, third, fourth, ..] = self.kinds.get(usize::from(kind))?;
        Some(i32::from_be_bytes([*first, *second, *third, *fourth]).into())
    }
}

/// The offset at a moment, or `None` if the data cannot be read.
fn offset_at(data: &[u8], seconds: i64) -> Option<i64> {
    let zone = read(data)?;
    let before = zone
        .moments
        .partition_point(|moment| i64::from_be_bytes(*moment) <= seconds);
    if before == zone.moments.len() && !zone.rule.is_empty() {
        return offset_by_rule(zone.rule, seconds);
    }
    let kind = match before.checked_sub(1) {
        Some(last) => *zone.kinds_after.get(last)?,
        // The first kind holds before the first change.
        None => 0,
    };
    zone.offset_of(kind)
}

/// The counts in the header of a block: of flags for UTC, flags for standard time, leap seconds,
/// changes, kinds, and letters.
type Counts = [usize; 6];

/// The header at the start of a block, and the data after it.
fn header(data: &[u8]) -> Option<(Counts, &[u8])> {
    let (header, rest) = data.split_first_chunk::<44>()?;
    let (counts, _) = header.get(20..)?.as_chunks::<4>();
    let mut read = [0; 6];
    for (count, bytes) in read.iter_mut().zip(counts) {
        *count = usize::try_from(u32::from_be_bytes(*bytes)).ok()?;
    }
    Some((read, rest))
}

/// Reads the second block, which has 8 bytes for each moment. The first one has 4, for old readers.
fn read(data: &[u8]) -> Option<Zone<'_>> {
    let ([utc, standard, leaps, changes, kinds, letters], rest) = header(data)?;
    let first = changes * 5 + kinds * 6 + letters + leaps * 8 + standard + utc;
    let ([utc, standard, leaps, changes, kinds, letters], rest) = header(rest.get(first..)?)?;
    let (moments, rest) = rest.split_at_checked(changes * 8)?;
    let (kinds_after, rest) = rest.split_at_checked(changes)?;
    let (kinds, rest) = rest.split_at_checked(kinds * 6)?;
    let rule = rest.get(letters + leaps * 12 + standard + utc..)?;
    Some(Zone {
        moments: moments.as_chunks().0,
        kinds_after,
        kinds: kinds.as_chunks().0,
        rule: str::from_utf8(rule).ok()?.trim(),
    })
}

/// The offset by a rule such as `CET-1CEST,M3.5.0,M10.5.0/3`: a name and an offset, then the same
/// for summer time, whose offset is one hour more if it is left out, and when that starts and ends.
fn offset_by_rule(rule: &str, seconds: i64) -> Option<i64> {
    let mut parts = rule.split(',');
    let (standard, rest) = named_offset(parts.next()?)?;
    let standard = standard?;
    if rest.is_empty() {
        return Some(standard);
    }
    let (summer, _) = named_offset(rest)?;
    let summer = summer.unwrap_or(standard + HOUR);
    let (start, end) = (parts.next()?, parts.next()?);
    let year = year_of((seconds + standard).div_euclid(DAY));
    let start = change(start, year)? - standard;
    let end = change(end, year)? - summer;
    let is_summer = if start < end {
        (start..end).contains(&seconds)
    } else {
        !(end..start).contains(&seconds)
    };
    Some(if is_summer { summer } else { standard })
}

/// Reads a name, such as `CET` or `<+03>`, and the offset after it if there is one, and gives the
/// text after them. The rules count the hours behind UTC, and we count those ahead of it.
fn named_offset(text: &str) -> Option<(Option<i64>, &str)> {
    let rest = if let Some(quoted) = text.strip_prefix('<') {
        quoted.split_once('>')?.1
    } else {
        text.trim_start_matches(|letter: char| letter.is_ascii_alphabetic())
    };
    let end = rest.find(|letter: char| letter == '<' || letter.is_ascii_alphabetic());
    let (offset, rest) = rest.split_at_checked(end.unwrap_or(rest.len()))?;
    if offset.is_empty() {
        return Some((None, rest));
    }
    Some((Some(-clock(offset)?), rest))
}

/// The seconds of `2`, `-1`, `2:45`, or `26`.
fn clock(text: &str) -> Option<i64> {
    let (is_negative, digits) = match text.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, text.trim_start_matches('+')),
    };
    let mut seconds = 0;
    let mut unit = HOUR;
    for part in digits.split(':') {
        seconds += part.parse::<i64>().ok()? * unit;
        unit /= 60;
    }
    Some(if is_negative { -seconds } else { seconds })
}

/// The seconds on the clocks of the zone from the start of 1970 to a change in `year`, such as
/// `M10.5.0/3`: on the last (5) Sunday (0) of October (10) at 3. Without a time, it is at 2.
fn change(rule: &str, year: i64) -> Option<i64> {
    let (on, at) = rule.split_once('/').unwrap_or((rule, "2"));
    let mut numbers = on.strip_prefix('M')?.split('.').map(str::parse::<i64>);
    let month = numbers.next()?.ok()?;
    let week = numbers.next()?.ok()?;
    let weekday = numbers.next()?.ok()?;
    let first = first_of_month(year, month);
    // The first day of 1970 was a Thursday, and the rules count from Sunday.
    let first_weekday = (first + 4).rem_euclid(7);
    let mut day = first + (weekday - first_weekday).rem_euclid(7) + (week - 1) * 7;
    if day >= first_of_month(year, month + 1) {
        day -= 7;
    }
    Some(day * DAY + clock(at)?)
}

/// The days from the start of 1970 to the first day of a month. The month 13 is the next January.
fn first_of_month(year: i64, month: i64) -> i64 {
    // The year begins in March here, so that the day that leap years add is its last one.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let leap_days = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leap_days + (153 * month + 2) / 5 - 719_468
}

/// The year of a day, counted from the start of 1970.
fn year_of(day: i64) -> i64 {
    // At most two years too early, and never too late.
    let guess = (day * 400).div_euclid(146_097) + 1969;
    let mut years = (guess..guess + 3).rev();
    let started = years.find(|year| day >= first_of_month(*year, 1));
    started.unwrap_or(guess)
}

#[cfg(test)]
mod tests {
    use super::{HOUR, first_of_month, offset_at, year_of};

    fn offset(name: &str, seconds: i64) -> Option<i64> {
        offset_at(jiff_tzdb::get(name)?.1, seconds)
    }

    // [PRG-58]
    #[test]
    fn a_zone_changes_its_offset_as_its_rule_says() {
        // The last Sunday of March and of October 2026, at 1 in UTC.
        for (change, before, after) in [(1_774_746_000, 1, 2), (1_792_890_000, 2, 1)] {
            assert_eq!(offset("Europe/Stockholm", change - 1), Some(before * HOUR));
            assert_eq!(offset("Europe/Stockholm", change), Some(after * HOUR));
        }
        // Summer in the south goes over the end of the year.
        assert_eq!(offset("Australia/Sydney", 1_767_225_600), Some(11 * HOUR));
        assert_eq!(offset("Australia/Sydney", 1_782_864_000), Some(10 * HOUR));
        assert_eq!(offset("Asia/Kolkata", 1_767_225_600), Some(19_800));
        assert_eq!(offset("UTC", 1_767_225_600), Some(0));
    }

    // [PRG-58]
    #[test]
    fn a_zone_has_its_old_offsets() {
        assert_eq!(offset("Europe/Berlin", i64::MIN), Some(3208));
        // Samoa went to the other side of the date line at the end of 2011.
        assert_eq!(offset("Pacific/Apia", 1_325_239_199), Some(-10 * HOUR));
        assert_eq!(offset("Pacific/Apia", 1_325_239_200), Some(14 * HOUR));
    }

    // [PRG-58]
    #[test]
    fn every_zone_can_be_read_at_every_time() {
        let mut count = 0;
        for name in jiff_tzdb::available() {
            count += 1;
            // About every two years, until long after the last change in the data.
            for step in -80..80 {
                let offset = offset(name, step * 75_000_000);
                assert!(
                    offset.is_some_and(|offset| offset.abs() < 16 * HOUR),
                    "{name}"
                );
            }
        }
        assert!(count > 500);
    }

    // [PRG-58]
    #[test]
    fn a_day_has_its_year() {
        for year in [
            -4001,
            -1,
            0,
            1,
            1900,
            1970,
            2000,
            2024,
            2026,
            9999,
            292_000_000,
        ] {
            let first = first_of_month(year, 1);
            assert_eq!((year_of(first - 1), year_of(first)), (year - 1, year));
        }
        assert_eq!(first_of_month(1970, 1), 0);
        assert_eq!(first_of_month(2026, 13), first_of_month(2027, 1));
    }
}
