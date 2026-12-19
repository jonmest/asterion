//! The text of numbers (TYP-50).

use asterion_abi::NumberType;

/// The digits of a whole number of the type with this code.
pub(crate) fn integer_text(value: u64, number: u64) -> String {
    match NumberType::from_code(number) {
        Some(
            NumberType::U8
            | NumberType::U16
            | NumberType::U32
            | NumberType::U64
            | NumberType::Usize,
        ) => value.to_string(),
        Some(
            NumberType::I8
            | NumberType::I16
            | NumberType::I32
            | NumberType::I64
            | NumberType::F32
            | NumberType::F64,
        )
        | None => value.cast_signed().to_string(),
    }
}

/// The text of a floating-point number, given by its bits: the shortest text that gives the same
/// number and has a `.` or an exponent. Numbers of 10^21 and more, and those below 10^-6, have an
/// exponent.
pub(crate) fn float_text(bits: u64, number: u64) -> String {
    let (scientific, value) = if NumberType::from_code(number) == Some(NumberType::F32) {
        let value = f32::from_bits(u32::try_from(bits & 0xffff_ffff).unwrap_or(0));
        (format!("{value:e}"), f64::from(value))
    } else {
        let value = f64::from_bits(bits);
        (format!("{value:e}"), value)
    };
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-Infinity" } else { "Infinity" }.to_owned();
    }
    let magnitude = value.abs();
    if magnitude != 0.0 && !(1e-6..1e21).contains(&magnitude) {
        return scientific;
    }
    decimal(&scientific)
}

/// Writes `1.25e2` as `125.0`.
fn decimal(scientific: &str) -> String {
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((scientific, "0"));
    let exponent: i64 = exponent.parse().unwrap_or(0);
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mantissa),
    };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let point = 1 + exponent;
    let length = i64::try_from(digits.len()).unwrap_or(0);
    let (whole, fraction) = if point <= 0 {
        let zeros = "0".repeat(usize::try_from(-point).unwrap_or(0));
        ("0".to_owned(), format!("{zeros}{digits}"))
    } else if point >= length {
        let zeros = "0".repeat(usize::try_from(point - length).unwrap_or(0));
        (format!("{digits}{zeros}"), String::new())
    } else {
        let at = usize::try_from(point).unwrap_or(0);
        let (whole, fraction) = digits.split_at(at);
        (whole.to_owned(), fraction.to_owned())
    };
    let fraction = fraction.trim_end_matches('0');
    let fraction = if fraction.is_empty() { "0" } else { fraction };
    format!("{sign}{whole}.{fraction}")
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;

    use super::float_text;

    fn text(value: f64) -> String {
        float_text(value.to_bits(), NumberType::F64.code())
    }

    // [TYP-50]
    #[test]
    fn floats_have_a_point_or_an_exponent() {
        assert_eq!(text(1.0), "1.0");
        assert_eq!(text(0.1), "0.1");
        assert_eq!(text(-2.5), "-2.5");
        assert_eq!(text(1e21), "1e21");
        assert_eq!(text(123_456.0), "123456.0");
        assert_eq!(text(1e-7), "1e-7");
        assert_eq!(text(0.000_001), "0.000001");
        assert_eq!(text(0.1 + 0.2), "0.30000000000000004");
        assert_eq!(text(f64::NAN), "NaN");
        assert_eq!(text(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(text(0.0), "0.0");
        assert_eq!(text(-0.0), "-0.0");
    }
}

/// The remainder of two floating-point numbers, given by their bits, as bits.
pub(crate) fn float_remainder(left: u64, right: u64, number: u64) -> u64 {
    if NumberType::from_code(number) == Some(NumberType::F32) {
        let bits = |word: u64| f32::from_bits(u32::try_from(word & 0xffff_ffff).unwrap_or(0));
        return u64::from((bits(left) % bits(right)).to_bits());
    }
    (f64::from_bits(left) % f64::from_bits(right)).to_bits()
}
