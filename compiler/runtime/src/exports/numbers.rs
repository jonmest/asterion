//! What compiled code calls for numbers: their text, reading them, conversions, and the functions
//! of floats.

use asterion_runtime_panics::failure;
use asterion_runtime_values::{numbers, text};

pub(crate) extern "C" fn ast_integer_text(value: u64, number: u64) -> u64 {
    text::new(numbers::integer_text(value, number).as_str())
}

pub(crate) extern "C" fn ast_float_text(bits: u64, number: u64) -> u64 {
    text::new(&numbers::float_text(bits, number))
}

pub(crate) extern "C" fn ast_float_shown(bits: u64, number: u64) -> u64 {
    text::new(&numbers::float_shown(bits, number))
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

pub(crate) extern "C" fn ast_try_convert(value: u64, from: u64, to: u64) -> u64 {
    numbers::try_convert(value, from, to)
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

pub(crate) extern "C" fn ast_shift_too_wide(count: u64, number: u64) -> u64 {
    failure::raise(&numbers::shift_too_wide(count, number))
}
