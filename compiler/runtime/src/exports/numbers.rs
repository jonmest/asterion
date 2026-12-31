//! What compiled code calls for numbers: their text, reading them, counting their bits, and the
//! functions of floats.

use asterion_runtime_panics::failure;
use asterion_runtime_values::{numbers, text};

pub(crate) extern "C" fn ast_integer_text(value: u64, number: u64) -> u64 {
    text::new(numbers::integer_text(value, number).as_str())
}

pub(crate) extern "C" fn ast_float_text(bits: u64, number: u64) -> u64 {
    text::new(numbers::float_text(bits, number).as_str())
}

pub(crate) extern "C" fn ast_float_remainder(left: u64, right: u64, number: u64) -> u64 {
    numbers::float_remainder(left, right, number)
}

pub(crate) extern "C" fn ast_fits(text: u64, number: u64) -> u64 {
    numbers::fits(text, number)
}

pub(crate) extern "C" fn ast_read_integer(text: u64, number: u64) -> u64 {
    numbers::read_integer(text, number)
}

pub(crate) extern "C" fn ast_read_float(text: u64, number: u64) -> u64 {
    numbers::read_float(text, number)
}

pub(crate) extern "C" fn ast_float_bits(word: u64) -> u64 {
    word
}

pub(crate) extern "C" fn ast_float_round(value: u64, number: u64) -> u64 {
    numbers::float_round(value, number)
}

pub(crate) extern "C" fn ast_float_pow(value: u64, power: u64, number: u64) -> u64 {
    numbers::float_pow(value, power, number)
}

pub(crate) extern "C" fn ast_float_sin(value: u64, number: u64) -> u64 {
    numbers::float_sin(value, number)
}

pub(crate) extern "C" fn ast_float_cos(value: u64, number: u64) -> u64 {
    numbers::float_cos(value, number)
}

pub(crate) extern "C" fn ast_float_tan(value: u64, number: u64) -> u64 {
    numbers::float_tan(value, number)
}

pub(crate) extern "C" fn ast_float_exp(value: u64, number: u64) -> u64 {
    numbers::float_exp(value, number)
}

pub(crate) extern "C" fn ast_float_ln(value: u64, number: u64) -> u64 {
    numbers::float_ln(value, number)
}

pub(crate) extern "C" fn ast_float_log2(value: u64, number: u64) -> u64 {
    numbers::float_log2(value, number)
}

pub(crate) extern "C" fn ast_float_log10(value: u64, number: u64) -> u64 {
    numbers::float_log10(value, number)
}

pub(crate) extern "C" fn ast_float_asin(value: u64, number: u64) -> u64 {
    numbers::float_asin(value, number)
}

pub(crate) extern "C" fn ast_float_acos(value: u64, number: u64) -> u64 {
    numbers::float_acos(value, number)
}

pub(crate) extern "C" fn ast_float_atan(value: u64, number: u64) -> u64 {
    numbers::float_atan(value, number)
}

pub(crate) extern "C" fn ast_float_atan2(y: u64, x: u64, number: u64) -> u64 {
    numbers::float_atan2(y, x, number)
}

pub(crate) extern "C" fn ast_float_hypot(value: u64, other: u64, number: u64) -> u64 {
    numbers::float_hypot(value, other, number)
}

pub(crate) extern "C" fn ast_count_ones(value: u64, number: u64) -> u64 {
    numbers::count_ones(value, number)
}

pub(crate) extern "C" fn ast_leading_zeros(value: u64, number: u64) -> u64 {
    numbers::leading_zeros(value, number)
}

pub(crate) extern "C" fn ast_trailing_zeros(value: u64, number: u64) -> u64 {
    numbers::trailing_zeros(value, number)
}

pub(crate) extern "C" fn ast_shift_too_wide(count: u64, number: u64) -> u64 {
    failure::raise(&numbers::shift_too_wide(count, number))
}
