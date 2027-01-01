//! The digits of a `numeric`.

use std::fmt::Write as _;

/// The digits of a `numeric`: groups of four digits, the place of the first group, the sign, and
/// the number of digits after the point.
pub(super) fn digits(raw: &[u8]) -> Option<String> {
    let (_, rest) = short(raw)?;
    let (first, rest) = short(rest)?;
    let (sign, rest) = short(rest)?;
    let (places, mut rest) = short(rest)?;
    let mut groups = Vec::with_capacity(rest.len() / 2);
    while !rest.is_empty() {
        let (group, after) = short(rest)?;
        if !(0..10_000).contains(&group) {
            return None;
        }
        groups.push(group);
        rest = after;
    }
    let sign = match sign.cast_unsigned() {
        0x0000 => "",
        0x4000 => "-",
        0xC000 => return Some("NaN".to_owned()),
        0xD000 => return Some("Infinity".to_owned()),
        0xF000 => return Some("-Infinity".to_owned()),
        _ => return None,
    };
    let places = usize::try_from(places).ok()?;
    let first = i32::from(first);
    let group = |place: i32| {
        let position = first - place;
        usize::try_from(position)
            .ok()
            .and_then(|position| groups.get(position))
            .copied()
            .unwrap_or(0)
    };
    let mut written = String::new();
    written.push_str(sign);
    write_whole(&mut written, first, &group)?;
    if places > 0 {
        written.push('.');
        write_after(&mut written, places, &group)?;
    }
    Some(written)
}

/// Writes the digits before the point.
fn write_whole(written: &mut String, first: i32, group: &impl Fn(i32) -> i16) -> Option<()> {
    let top = (0..=first.max(0)).rev().find(|&place| group(place) != 0);
    match top {
        None => written.push('0'),
        Some(top) => {
            write!(written, "{}", group(top)).ok()?;
            for place in (0..top).rev() {
                write!(written, "{:04}", group(place)).ok()?;
            }
        }
    }
    Some(())
}

/// Writes the digits after the point.
fn write_after(written: &mut String, places: usize, group: &impl Fn(i32) -> i16) -> Option<()> {
    let mut after = 0;
    let mut place = -1;
    while after < places {
        let mut digits = [b'0'; 4];
        let mut number = group(place);
        for position in (0..4).rev() {
            if let Some(slot) = digits.get_mut(position) {
                *slot = b'0' + u8::try_from(number % 10).unwrap_or(0);
            }
            number /= 10;
        }
        let take = (places - after).min(4);
        for digit in digits.iter().take(take) {
            written.push(char::from(*digit));
        }
        after += take;
        place -= 1;
    }
    Some(())
}

/// The first two bytes as a number, and the rest.
fn short(raw: &[u8]) -> Option<(i16, &[u8])> {
    let (first, rest) = raw.split_first_chunk::<2>()?;
    Some((i16::from_be_bytes(*first), rest))
}

#[cfg(test)]
mod tests {
    use super::digits;

    /// The digits of a `numeric` of these groups.
    fn numeric(groups: &[i16], first: i16, sign: u16, places: i16) -> Option<String> {
        let count = i16::try_from(groups.len()).unwrap_or(0);
        let head = [count, first, sign.cast_signed(), places];
        let raw: Vec<u8> = head
            .iter()
            .chain(groups)
            .flat_map(|number| number.to_be_bytes())
            .collect();
        digits(&raw)
    }

    // [PRG-28]
    #[test]
    fn a_numeric_keeps_its_digits() {
        assert_eq!(numeric(&[], 0, 0, 0).as_deref(), Some("0"));
        assert_eq!(numeric(&[], 0, 0, 2).as_deref(), Some("0.00"));
        assert_eq!(numeric(&[12, 5000], 0, 0, 2).as_deref(), Some("12.50"));
        assert_eq!(numeric(&[1], 1, 0x4000, 0).as_deref(), Some("-10000"));
        let long = numeric(&[1, 2345, 6789], 1, 0, 3);
        assert_eq!(long.as_deref(), Some("12345.678"));
        assert_eq!(numeric(&[7], -2, 0, 8).as_deref(), Some("0.00000007"));
        assert_eq!(numeric(&[], 0, 0xC000, 0).as_deref(), Some("NaN"));
    }

    // [PRG-125]
    #[test]
    fn a_numeric_that_the_server_never_sends_is_not_read() {
        assert_eq!(numeric(&[-1], 0, 0, 0), None);
        assert_eq!(numeric(&[1], 0, 0x1234, 0), None);
        assert_eq!(numeric(&[1], 0, 0, -1), None);
        assert_eq!(digits(&[0, 1, 0]), None);
        // The point can be far from the only digit.
        let small = numeric(&[1], i16::MIN, 0, i16::MAX).unwrap();
        assert_eq!(small.len(), 32_769);
    }
}
