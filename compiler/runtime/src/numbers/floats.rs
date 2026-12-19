//! Floating-point operations that the runtime library does (TYP-47, TYP-48).

use asterion_abi::NumberType;

use crate::failure;

use super::words;

/// The nearest whole number to a floating-point number, with a half going away from zero (TYP-47).
pub(crate) fn float_round(word: u64, number: u64) -> u64 {
    float_unary(word, number, f64::round)
}

/// One floating-point number raised to another (TYP-47).
pub(crate) fn float_pow(word: u64, power: u64, number: u64) -> u64 {
    float_binary(word, power, number, f64::powf)
}

/// The sine of a floating-point number (TYP-47).
pub(crate) fn float_sin(word: u64, number: u64) -> u64 {
    float_unary(word, number, f64::sin)
}

/// The cosine of a floating-point number (TYP-47).
pub(crate) fn float_cos(word: u64, number: u64) -> u64 {
    float_unary(word, number, f64::cos)
}

/// The tangent of a floating-point number (TYP-47).
pub(crate) fn float_tan(word: u64, number: u64) -> u64 {
    float_unary(word, number, f64::tan)
}

/// `e` raised to a floating-point number (TYP-47).
pub(crate) fn float_exp(word: u64, number: u64) -> u64 {
    float_unary(word, number, f64::exp)
}

/// The natural logarithm of a floating-point number (TYP-47).
pub(crate) fn float_ln(word: u64, number: u64) -> u64 {
    float_unary(word, number, f64::ln)
}

/// A function of one floating-point number, rounded to `f32` when it is one (TYP-47).
fn float_unary(word: u64, number: u64, operation: fn(f64) -> f64) -> u64 {
    if words::is_single(number) {
        let value = f64::from(words::single(word));
        words::single_word(words::nearest_single(operation(value)))
    } else {
        operation(f64::from_bits(word)).to_bits()
    }
}

/// A function of two floating-point numbers, rounded to `f32` when they are (TYP-47).
fn float_binary(left: u64, right: u64, number: u64, operation: fn(f64, f64) -> f64) -> u64 {
    if words::is_single(number) {
        let left = f64::from(words::single(left));
        let right = f64::from(words::single(right));
        words::single_word(words::nearest_single(operation(left, right)))
    } else {
        operation(f64::from_bits(left), f64::from_bits(right)).to_bits()
    }
}

/// Stops the program because a shift is by the width of the type or more (TYP-48).
pub(crate) fn shift_too_wide(count: u64, number: u64) -> ! {
    let found = NumberType::from_code(number);
    let name = found.map_or("?", NumberType::name);
    let signed = matches!(
        found,
        Some(NumberType::I8 | NumberType::I16 | NumberType::I32 | NumberType::I64)
    );
    let article = if signed { "an" } else { "a" };
    failure::panic(&format!("cannot shift {article} `{name}` by {count} bits"))
}

#[cfg(test)]
mod tests {
    use asterion_abi::NumberType;

    use super::{float_cos, float_exp, float_ln, float_pow, float_round, float_sin, float_tan};

    // [TYP-47]
    #[test]
    fn floating_point_functions_work_for_both_types() {
        let double = |value: f64| value.to_bits();
        let code = NumberType::F64.code();
        assert_eq!(float_round(double(2.5), code), double(3.0));
        assert_eq!(float_round(double(-2.5), code), double(-3.0));
        assert_eq!(float_pow(double(2.0), double(10.0), code), double(1024.0));
        assert_eq!(float_sin(double(0.0), code), double(0.0));
        assert_eq!(float_cos(double(0.0), code), double(1.0));
        assert_eq!(float_tan(double(0.0), code), double(0.0));
        assert_eq!(float_exp(double(0.0), code), double(1.0));
        assert_eq!(float_ln(double(1.0), code), double(0.0));
        let single_code = NumberType::F32.code();
        let f32_bits = |value: f32| u64::from(value.to_bits());
        assert_eq!(float_round(f32_bits(1.5), single_code), f32_bits(2.0));
        assert_eq!(
            float_pow(f32_bits(2.0), f32_bits(0.5), single_code),
            f32_bits(2.0_f32.sqrt())
        );
        assert_eq!(float_sin(f32_bits(0.0), single_code), f32_bits(0.0));
        assert_eq!(float_cos(f32_bits(0.0), single_code), f32_bits(1.0));
    }
}
