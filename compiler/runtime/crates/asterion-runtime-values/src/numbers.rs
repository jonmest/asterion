//! The numbers of the runtime library: their text, reading them, and the
//! operations that are not a machine instruction.

mod bits;
mod conversions;
mod dates;
mod float_text;
mod floats;
mod reading;
mod text;
mod words;

pub use bits::{count_ones, leading_zeros, trailing_zeros};
pub use dates::date;
pub use float_text::{FloatText, float_text};
pub use floats::{
    float_acos, float_asin, float_atan, float_atan2, float_cos, float_exp, float_hypot, float_ln,
    float_log2, float_log10, float_pow, float_round, float_sin, float_tan, shift_too_wide,
};
pub use reading::{fits, read_float, read_integer};
pub use text::{Digits, float_remainder, integer_text};
