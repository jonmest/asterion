//! The text of floating-point numbers (TYP-50), the same as the JavaScript target writes it.

use std::fmt::{self, Write as _};
use std::str;

use super::words;

/// The text of a floating-point number, written on the stack.
pub struct FloatText {
    bytes: [u8; LONGEST],
    length: usize,
}

/// `-0.00000` and 17 digits after it.
const LONGEST: usize = 25;

impl FloatText {
    fn new() -> Self {
        Self {
            bytes: [0; LONGEST],
            length: 0,
        }
    }

    /// The text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        let written = self.bytes.get(..self.length).unwrap_or_default();
        str::from_utf8(written).unwrap_or_default()
    }

    /// Writes bytes after the others.
    fn put(&mut self, bytes: &[u8]) {
        let end = self.length.saturating_add(bytes.len());
        if let Some(place) = self.bytes.get_mut(self.length..end) {
            place.copy_from_slice(bytes);
            self.length = end;
        }
    }
}

/// The text of a floating-point number, given by its bits: the shortest text that gives the same
/// number and has a `.` or an exponent. Numbers of 10^21 and more, and those below 10^-6, have an
/// exponent.
#[must_use]
pub fn float_text(bits: u64, number: u64) -> FloatText {
    let single = words::is_single(number).then(|| words::single(bits));
    let value = single.map_or(f64::from_bits(bits), f64::from);
    let mut text = FloatText::new();
    if value.is_nan() {
        text.put(b"NaN");
        return text;
    }
    if value.is_sign_negative() {
        text.put(b"-");
    }
    if value.is_infinite() {
        text.put(b"Infinity");
        return text;
    }
    let size = value.abs();
    if single.is_none() {
        if let Some(whole) = exact_whole(size) {
            write_whole(whole, &mut text);
            return text;
        }
        if let Some((digits, places)) = exact_decimal(size) {
            write_exact_decimal(digits, places, &mut text);
            return text;
        }
    }
    let number = match single {
        _ if size == 0.0 => Decimal::new(),
        Some(single) => shortest_single(single.abs()),
        None => shortest_double(size),
    };
    write(&number, &mut text);
    text
}

/// A finite number that is a whole number below 2^53, which every decimal digit of fits.
fn exact_whole(value: f64) -> Option<u64> {
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0 || value >= 9_007_199_254_740_992.0
    {
        return None;
    }
    let bits = value.to_bits();
    let exponent = (bits >> 52) & 0x7ff;
    if exponent == 0 {
        return (bits == 0).then_some(0);
    }
    let mantissa = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    let shift = i64::try_from(exponent).ok()? - 1075;
    if shift >= 0 {
        let shift = u32::try_from(shift).ok()?;
        let whole = mantissa.checked_shl(shift)?;
        (whole >> shift == mantissa).then_some(whole)
    } else {
        let shift = u32::try_from(-shift).ok()?;
        if shift >= 64 {
            return Some(0);
        }
        let whole = mantissa >> shift;
        ((whole << shift) == mantissa).then_some(whole)
    }
}

/// The powers of five for the places of a short decimal.
const POWERS_OF_FIVE: [u128; 19] = {
    let mut powers = [1u128; 19];
    let mut at = 1;
    while at < 19 {
        powers[at] = powers[at - 1] * 5;
        at += 1;
    }
    powers
};

/// A finite number that is exactly a decimal with at most 18 places and fewer than 2^53 digits
/// when scaled by them, which makes that decimal the shortest text that gives the number back.
fn exact_decimal(value: f64) -> Option<(u64, u32)> {
    let bits = value.to_bits();
    let exponent = (bits >> 52) & 0x7ff;
    if exponent == 0 || exponent == 0x7ff {
        return None;
    }
    let mut mantissa = (bits & ((1u64 << 52) - 1)) | (1u64 << 52);
    let mut exponent2 = i64::try_from(exponent).ok()? - 1075;
    if exponent2 >= 0 {
        return None;
    }
    let max_strip = u32::try_from(-exponent2).ok()?;
    let trailing = mantissa.trailing_zeros().min(max_strip);
    mantissa >>= trailing;
    exponent2 += i64::from(trailing);
    if exponent2 >= 0 {
        return None;
    }
    let places = u32::try_from(-exponent2).ok()?;
    if places > 18 {
        return None;
    }
    let power = *POWERS_OF_FIVE.get(usize::try_from(places).ok()?)?;
    let digits = u128::from(mantissa) * power;
    if digits >= (1u128 << 53) {
        return None;
    }
    Some((u64::try_from(digits).ok()?, places))
}

/// Writes a whole number and `.0`.
fn write_whole(mut whole: u64, text: &mut FloatText) {
    let mut buffer = [b'0'; 20];
    let mut at = buffer.len();
    loop {
        at -= 1;
        if let Some(place) = buffer.get_mut(at) {
            *place = b'0' + u8::try_from(whole % 10).unwrap_or(0);
        }
        whole /= 10;
        if whole == 0 {
            break;
        }
    }
    text.put(buffer.get(at..).unwrap_or_default());
    text.put(b".0");
}

/// Writes a decimal with this many digits, the last `places` of them after the point.
fn write_exact_decimal(mut digits: u64, places: u32, text: &mut FloatText) {
    let mut buffer = [b'0'; 20];
    let mut at = buffer.len();
    let mut count = 0usize;
    if digits == 0 {
        at -= 1;
        count = 1;
    } else {
        while digits > 0 {
            at -= 1;
            if let Some(place) = buffer.get_mut(at) {
                *place = b'0' + u8::try_from(digits % 10).unwrap_or(0);
            }
            digits /= 10;
            count += 1;
        }
    }
    let written = buffer.get(at..).unwrap_or_default();
    let places = usize::try_from(places).unwrap_or(0);
    if count <= places {
        text.put(b"0.");
        text.put(zeros(places - count));
        text.put(written);
    } else {
        let point = count - places;
        let (whole, fraction) = written.split_at_checked(point).unwrap_or((written, &[]));
        text.put(whole);
        text.put(b".");
        text.put(fraction);
    }
}

/// The most significant digits that an `f64` needs to be told apart from the others.
const DOUBLE_DIGITS: usize = 17;

/// The same for an `f32`.
const SINGLE_DIGITS: usize = 9;

/// A number that is not negative, in decimal: its significant digits times a power of ten.
#[derive(Debug, Clone, Copy)]
struct Decimal {
    /// The digits, of which the first `count` count. There are no zeros at the end, and none at all for zero.
    digits: [u8; DOUBLE_DIGITS],
    count: usize,
    /// The power of ten of the first digit: 2 for `125`.
    exponent: i32,
    /// What of an exponent has been read: nothing, its `e`, or a `-` as well.
    sign: Option<i32>,
}

/// Reads what Rust writes for `{:e}`, such as `1.25e-7`, without a text between.
impl fmt::Write for Decimal {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        for byte in part.bytes() {
            match (byte, self.sign) {
                (b'0'..=b'9', None) => {
                    let place = self.digits.get_mut(self.count).ok_or(fmt::Error)?;
                    *place = byte;
                    self.count += 1;
                }
                (b'0'..=b'9', Some(sign)) => {
                    self.exponent = self.exponent * 10 + sign * i32::from(byte - b'0');
                }
                (b'e', None) => self.sign = Some(1),
                (b'-', Some(_)) => self.sign = Some(-1),
                _ => {}
            }
        }
        Ok(())
    }
}

impl Decimal {
    fn new() -> Self {
        Self {
            digits: [b'0'; DOUBLE_DIGITS],
            count: 0,
            exponent: 0,
            sign: None,
        }
    }

    /// The number that Rust writes so with `{:e}`.
    fn read(written: fmt::Arguments<'_>) -> Self {
        let mut number = Self::new();
        // It has at most as many digits as there is room for.
        number.write_fmt(written).ok();
        number.trim();
        number
    }

    /// The nearest number to `value` with `count` digits. In the middle between two, the last digit is even.
    fn nearest(value: f64, count: usize) -> Self {
        let precision = count.saturating_sub(1);
        Self::read(format_args!("{value:.precision$e}"))
    }

    fn trim(&mut self) {
        while self.count > 0 && self.digits().last() == Some(&b'0') {
            self.count -= 1;
        }
    }

    fn digits(&self) -> &[u8] {
        self.digits.get(..self.count).unwrap_or_default()
    }

    /// The `f64` nearest to the number.
    fn to_double(self) -> f64 {
        let mut text = FloatText::new();
        let (first, rest) = self.digits().split_at_checked(1).unwrap_or_default();
        text.put(first);
        text.put(b".");
        text.put(rest);
        write_exponent(self.exponent, &mut text);
        text.as_str().parse().unwrap_or(f64::NAN)
    }

    /// Whether `value` can be exactly in the middle between two numbers with `count` digits, of which this
    /// is one. Then its last binary digit stands for as much as the last decimal one of the middle, which is
    /// a 5: half of a power of ten has the same power of two.
    fn can_have_middle(&self, value: f64, count: usize) -> bool {
        let last = i64::from(self.exponent) + 1 - i64::try_from(count).unwrap_or(i64::MAX);
        last_binary_digit(value) == last - 1
    }
}

/// The power of two of the last binary digit of a number above 0 that is 1.
fn last_binary_digit(value: f64) -> i64 {
    let bits = value.to_bits();
    let fraction = bits & ((1 << 52) - 1);
    let exponent = i64::try_from(bits >> 52 & 0x7ff).unwrap_or(0);
    let (whole, exponent) = if exponent == 0 {
        (fraction, 1)
    } else {
        (fraction | 1 << 52, exponent)
    };
    exponent - 1075 + i64::from(whole.trailing_zeros())
}

/// The shortest digits of an `f64` that give it back. When two are as near, JavaScript takes the
/// one with an even last digit, and Rust the larger one, so this asks Rust again for the nearest
/// digits of that length, which it rounds to even.
fn shortest_double(value: f64) -> Decimal {
    let shortest = Decimal::read(format_args!("{value:e}"));
    if shortest.can_have_middle(value, shortest.count) {
        let nearest = Decimal::nearest(value, shortest.count);
        if nearest.to_double().to_bits() == value.to_bits() {
            return nearest;
        }
    }
    shortest
}

/// The digits of an `f32` as JavaScript finds them: rounded to 1, 2, 3, ... significant digits,
/// with a half going away from zero, until the `f64` of the digits, rounded to an `f32`, gives the
/// number back. That is not always the shortest text.
///
/// With fewer digits than the shortest text has, only one number can still do that: one that is so close to
/// the border of what gives `value` back that its `f64` is the border itself. If it has more than one digit
/// less, zeros at its end make it a number with one digit less, and no such number is closer to `value`, or
/// the shortest text would have been shorter. So this begins with one digit less.
fn shortest_single(value: f32) -> Decimal {
    let double = f64::from(value);
    let shortest = Decimal::read(format_args!("{value:e}"));
    for count in shortest.count.saturating_sub(1).max(1)..SINGLE_DIGITS {
        let rounded = rounded(double, count);
        if words::nearest_single(rounded.to_double()).to_bits() == value.to_bits() {
            return rounded;
        }
    }
    rounded(double, SINGLE_DIGITS)
}

/// The nearest number to `value` with `count` digits. In the middle between two, it is the larger one.
fn rounded(value: f64, count: usize) -> Decimal {
    let nearest = Decimal::nearest(value, count);
    if nearest.can_have_middle(value, count) || nearest.can_have_middle(value, count + 1) {
        // Then one digit more is all that the number has.
        let mut middle = Decimal::nearest(value, count + 1);
        let is_middle = middle.count == count + 1
            && middle.digits().last() == Some(&b'5')
            && middle.to_double().to_bits() == value.to_bits();
        if is_middle {
            middle.round_up();
            return middle;
        }
    }
    nearest
}

impl Decimal {
    /// Leaves the last digit out and adds one to the one before it.
    fn round_up(&mut self) {
        self.count = self.count.saturating_sub(1);
        while let Some(last) = self.count.checked_sub(1) {
            let Some(digit) = self.digits.get_mut(last) else {
                return;
            };
            if *digit < b'9' {
                *digit += 1;
                return;
            }
            self.count = last;
        }
        // All of them were 9.
        self.digits = [b'0'; DOUBLE_DIGITS];
        if let Some(first) = self.digits.first_mut() {
            *first = b'1';
        }
        self.count = 1;
        self.exponent += 1;
    }
}

/// Writes the number as JavaScript does, with `.0` added if it would have neither a `.` nor
/// an exponent.
fn write(number: &Decimal, text: &mut FloatText) {
    let digits = number.digits();
    // The number is `0.digits` times ten to the power of `point`.
    let point = number.exponent + 1;
    let before = usize::try_from(point).unwrap_or(0);
    let after = usize::try_from(-point).unwrap_or(0);
    if digits.is_empty() {
        text.put(b"0.0");
    } else if digits.len() <= before && before <= 21 {
        text.put(digits);
        text.put(zeros(before - digits.len()));
        text.put(b".0");
    } else if 0 < before && before <= 21 {
        let (whole, fraction) = digits.split_at_checked(before).unwrap_or((digits, &[]));
        text.put(whole);
        text.put(b".");
        text.put(fraction);
    } else if before == 0 && after < 6 {
        text.put(b"0.");
        text.put(zeros(after));
        text.put(digits);
    } else {
        let (first, rest) = digits.split_at_checked(1).unwrap_or((digits, &[]));
        text.put(first);
        if !rest.is_empty() {
            text.put(b".");
            text.put(rest);
        }
        write_exponent(number.exponent, text);
    }
}

/// `e` and the exponent.
fn write_exponent(exponent: i32, text: &mut FloatText) {
    text.put(if exponent < 0 { b"e-" } else { b"e" });
    let size = exponent.unsigned_abs();
    for power in [100, 10, 1] {
        if size >= power || power == 1 {
            let digit = u8::try_from(size / power % 10).unwrap_or(0);
            text.put(&[b'0' + digit]);
        }
    }
}

/// `count` zeros, of 21 at most.
fn zeros(count: usize) -> &'static [u8] {
    b"000000000000000000000".get(..count).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;

    use super::float_text;

    fn double(value: f64) -> String {
        let text = float_text(value.to_bits(), NumberType::F64.code());
        text.as_str().to_owned()
    }

    fn single(bits: u32) -> String {
        let text = float_text(u64::from(bits), NumberType::F32.code());
        text.as_str().to_owned()
    }

    // [TYP-50]
    #[test]
    fn floats_have_a_point_or_an_exponent() {
        assert_eq!(double(1.0), "1.0");
        assert_eq!(double(0.1), "0.1");
        assert_eq!(double(-2.5), "-2.5");
        assert_eq!(double(1e21), "1e21");
        assert_eq!(double(123_456.0), "123456.0");
        assert_eq!(double(1e-7), "1e-7");
        assert_eq!(double(0.000_001), "0.000001");
        assert_eq!(double(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(double(f64::NAN), "NaN");
        assert_eq!(double(f64::NEG_INFINITY), "-Infinity");
    }

    // [TYP-50]
    #[test]
    fn zero_keeps_its_sign_and_exponents_have_no_plus() {
        assert_eq!(double(0.0), "0.0");
        assert_eq!(double(-0.0), "-0.0");
        assert_eq!(double(1.5e300), "1.5e300");
        assert_eq!(double(-2.5e-7), "-2.5e-7");
        assert_eq!(double(5e-324), "5e-324");
    }

    // [TYP-50]
    #[test]
    fn doubles_take_the_even_digit_between_two_as_near() {
        // These are the texts of `String(value)` in JavaScript. Each number is exactly between two
        // texts of the same length.
        assert_eq!(double(2f64.powi(-25)), "2.9802322387695312e-8");
        assert_eq!(double(626_352_750_482_887.0 + 0.25), "626352750482887.2");
        assert_eq!(
            double(-18_985_994_893_425.0 - 0.5625),
            "-18985994893425.562"
        );
        assert_eq!(double(626_352_750_482_887.0 + 0.75), "626352750482887.8");
    }

    // [TYP-50]
    #[test]
    fn singles_have_the_digits_that_javascript_finds() {
        // These are the texts of the JavaScript runtime's `shortText` for the same bits.
        assert_eq!(single(1.5f32.to_bits()), "1.5");
        assert_eq!(single(0.1f32.to_bits()), "0.1");
        assert_eq!(single(16_777_216f32.to_bits()), "16777216.0");
        assert_eq!(single(260_046_848), "1.26217745e-29");
        assert_eq!(single(1_795_162_112), "1.54742505e26");
        assert_eq!(single(1_820_327_936), "1.23794004e27");
        assert_eq!(single(897_988_541), "0.000001");
        assert_eq!(single(3_045_472_189), "-0.000001");
        assert_eq!(single((-0.0f32).to_bits()), "-0.0");
        assert_eq!(single(f32::MAX.to_bits()), "3.4028235e38");
        // Exactly between two texts of this length.
        assert_eq!(single(1_159_725_696), "2560.1563");
        assert_eq!(single(1), "1e-45");
        assert_eq!(single(f32::NAN.to_bits()), "NaN");
        assert_eq!(single(f32::INFINITY.to_bits()), "Infinity");
    }
}
