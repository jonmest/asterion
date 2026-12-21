//! The text of numbers (TYP-50), the same as the JavaScript target writes it.

use std::str;

use asterion_abi::NumberType;

use super::words;

/// The digits of a whole number, with its sign, written on the stack, so that making its text
/// needs no other memory than the text.
pub struct Digits {
    /// The digits at the end, after `start`: a sign and up to 20 digits.
    bytes: [u8; 21],
    start: usize,
}

impl Digits {
    /// The digits as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        let written = self.bytes.get(self.start..).unwrap_or_default();
        str::from_utf8(written).unwrap_or_default()
    }

    /// Writes a byte before the others.
    fn put(&mut self, byte: u8) {
        self.start = self.start.saturating_sub(1);
        if let Some(place) = self.bytes.get_mut(self.start) {
            *place = byte;
        }
    }
}

/// The digits of a whole number of the type with this code.
#[must_use]
pub fn integer_text(value: u64, number: u64) -> Digits {
    let signed = match NumberType::from_code(number) {
        Some(
            NumberType::U8
            | NumberType::U16
            | NumberType::U32
            | NumberType::U64
            | NumberType::Usize,
        ) => false,
        Some(
            NumberType::I8
            | NumberType::I16
            | NumberType::I32
            | NumberType::I64
            | NumberType::F32
            | NumberType::F64,
        )
        | None => true,
    };
    let negative = signed && value.cast_signed() < 0;
    let mut left = if negative {
        value.cast_signed().unsigned_abs()
    } else {
        value
    };
    let mut digits = Digits {
        bytes: [0; 21],
        start: 21,
    };
    loop {
        digits.put(b'0' + u8::try_from(left % 10).unwrap_or_default());
        left /= 10;
        if left == 0 {
            break;
        }
    }
    if negative {
        digits.put(b'-');
    }
    digits
}

/// The text of a floating-point number, given by its bits: the shortest text that gives the same
/// number and has a `.` or an exponent. Numbers of 10^21 and more, and those below 10^-6, have an
/// exponent.
#[must_use]
pub fn float_text(bits: u64, number: u64) -> String {
    let (value, single) = if NumberType::from_code(number) == Some(NumberType::F32) {
        let single = f32::from_bits(u32::try_from(bits & 0xffff_ffff).unwrap_or(0));
        (f64::from(single), Some(single))
    } else {
        (f64::from_bits(bits), None)
    };
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-Infinity" } else { "Infinity" }.to_owned();
    }
    let digits = match single {
        Some(single) => shortest_single(single),
        None => shortest_double(value),
    };
    written(&digits)
}

/// The text of a floating-point number as `String(value)` of JavaScript writes it, which is how a
/// failure that ends a test shows it: no `.0` for a whole number, `e+21` for a large one, and no
/// sign for zero. An `f32` is shown as the `f64` that has the same value.
#[must_use]
pub fn float_shown(bits: u64, number: u64) -> String {
    let double = if NumberType::from_code(number) == Some(NumberType::F32) {
        let single = f32::from_bits(u32::try_from(bits & 0xffff_ffff).unwrap_or(0));
        f64::from(single).to_bits()
    } else {
        bits
    };
    let text = float_text(double, NumberType::F64.code());
    let text = text.strip_suffix(".0").unwrap_or(&text);
    match text.split_once('e') {
        Some((mantissa, exponent)) if !exponent.starts_with('-') => {
            format!("{mantissa}e+{exponent}")
        }
        _ if text == "-0" => "0".to_owned(),
        _ => text.to_owned(),
    }
}

/// The most significant digits that an `f32` needs to be told apart from the others.
const SINGLE_DIGITS: usize = 9;

/// Enough digits after the point to write any `f32` exactly: the longest one has 112 significant
/// digits.
const EXACT_SINGLE: usize = 120;

/// A number in decimal: its significant digits times a power of ten.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Decimal {
    /// Whether it is below zero.
    negative: bool,
    /// The digits, without zeros at the end, and `0` for zero.
    digits: String,
    /// The power of ten of the first digit: 2 for `125`.
    exponent: i64,
}

impl Decimal {
    /// The `f64` nearest to the number.
    fn nearest_double(&self) -> f64 {
        let sign = if self.negative { "-" } else { "" };
        let length = i64::try_from(self.digits.len()).unwrap_or(1);
        let exponent = self.exponent - (length - 1);
        let text = format!("{sign}{}e{exponent}", self.digits);
        text.parse().unwrap_or(f64::NAN)
    }
}

/// The digits of text such as `-1.25e2`, which Rust writes for `{:e}`.
fn decimal(scientific: &str) -> Decimal {
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((scientific, "0"));
    let (negative, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, mantissa),
    };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    Decimal {
        negative,
        digits: if digits.is_empty() { "0" } else { digits }.to_owned(),
        exponent: exponent.parse().unwrap_or(0),
    }
}

/// The shortest digits of an `f64` that give it back. When two are as near, JavaScript takes the
/// one with an even last digit, and Rust the larger one, so this asks Rust again for the nearest
/// digits of that length, which it rounds to even.
fn shortest_double(value: f64) -> Decimal {
    let shortest = decimal(&format!("{value:e}"));
    let odd = shortest.digits.ends_with(['1', '3', '5', '7', '9']);
    let precision = shortest.digits.len().saturating_sub(1);
    if !odd {
        return shortest;
    }
    let nearest = format!("{value:.precision$e}");
    if nearest.parse::<f64>().map(f64::to_bits) == Ok(value.to_bits()) {
        decimal(&nearest)
    } else {
        shortest
    }
}

/// The digits of an `f32` as JavaScript finds them: rounded to 1, 2, 3, ... significant digits,
/// with a half going away from zero, until the `f64` of the digits, rounded to an `f32`, gives the
/// number back. That is not always the shortest text. JavaScript writes zero without a sign.
fn shortest_single(value: f32) -> Decimal {
    if value == 0.0 {
        return decimal("0e0");
    }
    let exact = decimal(&format!("{:.EXACT_SINGLE$e}", f64::from(value)));
    for count in 1..SINGLE_DIGITS {
        let rounded = rounded(&exact, count);
        if words::nearest_single(rounded.nearest_double()).to_bits() == value.to_bits() {
            return rounded;
        }
    }
    rounded(&exact, SINGLE_DIGITS)
}

/// The first `count` digits, the last one rounded with a half going up.
fn rounded(number: &Decimal, count: usize) -> Decimal {
    let digits = number.digits.as_str();
    let (first, rest) = digits.split_at_checked(count).unwrap_or((digits, ""));
    let mut kept: Vec<u8> = first.bytes().collect();
    let mut exponent = number.exponent;
    if rest.as_bytes().first().is_some_and(|digit| *digit >= b'5') {
        let carried = carry(&mut kept);
        if carried {
            kept.insert(0, b'1');
            kept.pop();
            exponent += 1;
        }
    }
    let kept = String::from_utf8_lossy(&kept);
    Decimal {
        negative: number.negative,
        digits: kept.trim_end_matches('0').to_owned(),
        exponent,
    }
}

/// Adds one to the last digit, and says whether the first one went past 9.
fn carry(digits: &mut [u8]) -> bool {
    for digit in digits.iter_mut().rev() {
        if *digit == b'9' {
            *digit = b'0';
        } else {
            *digit += 1;
            return false;
        }
    }
    true
}

/// The number written as JavaScript writes it, with `.0` added if it would have neither a `.` nor
/// an exponent.
fn written(number: &Decimal) -> String {
    let sign = if number.negative { "-" } else { "" };
    let digits = number.digits.as_str();
    let count = i64::try_from(digits.len()).unwrap_or(i64::MAX);
    // The number is `0.digits` times ten to the power of `point`.
    let point = number.exponent + 1;
    let body = if digits == "0" {
        "0.0".to_owned()
    } else if count <= point && point <= 21 {
        format!("{digits}{}.0", zeros(point - count))
    } else if 0 < point && point <= 21 {
        let at = usize::try_from(point).unwrap_or(0);
        let (whole, fraction) = digits.split_at_checked(at).unwrap_or((digits, ""));
        format!("{whole}.{fraction}")
    } else if -6 < point && point <= 0 {
        format!("0.{}{digits}", zeros(-point))
    } else {
        let (first, rest) = digits.split_at_checked(1).unwrap_or((digits, ""));
        let point = if rest.is_empty() { "" } else { "." };
        format!("{first}{point}{rest}e{}", number.exponent)
    };
    format!("{sign}{body}")
}

/// `count` zeros.
fn zeros(count: i64) -> String {
    "0".repeat(usize::try_from(count).unwrap_or(0))
}

/// The remainder of two floating-point numbers, given by their bits, as bits (TYP-47).
#[must_use]
pub fn float_remainder(left: u64, right: u64, number: u64) -> u64 {
    if words::is_single(number) {
        return words::single_word(words::single(left) % words::single(right));
    }
    (f64::from_bits(left) % f64::from_bits(right)).to_bits()
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;

    use super::{float_shown, float_text, integer_text};

    fn double(value: f64) -> String {
        float_text(value.to_bits(), NumberType::F64.code())
    }

    fn single(bits: u32) -> String {
        float_text(u64::from(bits), NumberType::F32.code())
    }

    // [TYP-50]
    #[test]
    fn whole_numbers_are_their_digits_with_a_sign_if_negative() {
        let signed = |value: i64| integer_text(value.cast_unsigned(), NumberType::I64.code());
        let unsigned = |value: u64| integer_text(value, NumberType::U64.code());
        for value in [0, 7, -7, 42, -10, 1_000_000, i64::MAX, i64::MIN] {
            assert_eq!(signed(value).as_str(), value.to_string());
        }
        for value in [0, 9, 10, 99, 100, u64::MAX] {
            assert_eq!(unsigned(value).as_str(), value.to_string());
        }
        let small = integer_text(u64::MAX, NumberType::I32.code());
        assert_eq!(small.as_str(), "-1");
    }

    // [MOD-23]
    #[test]
    fn failure_messages_write_floats_as_javascript_does() {
        let shown = |value: f64| float_shown(value.to_bits(), NumberType::F64.code());
        assert_eq!(shown(2.0), "2");
        assert_eq!(shown(1.5), "1.5");
        assert_eq!(shown(-0.0), "0");
        assert_eq!(shown(1e21), "1e+21");
        assert_eq!(shown(1e-7), "1e-7");
        assert_eq!(shown(-3.0), "-3");
        assert_eq!(shown(f64::NAN), "NaN");
        assert_eq!(shown(f64::NEG_INFINITY), "-Infinity");
        let single = float_shown(u64::from(0.1f32.to_bits()), NumberType::F32.code());
        assert_eq!(single, "0.10000000149011612");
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
        assert_eq!(single((-0.0f32).to_bits()), "0.0");
        assert_eq!(single(f32::MAX.to_bits()), "3.4028235e38");
        assert_eq!(single(1), "1e-45");
        assert_eq!(single(f32::NAN.to_bits()), "NaN");
        assert_eq!(single(f32::INFINITY.to_bits()), "Infinity");
    }
}
