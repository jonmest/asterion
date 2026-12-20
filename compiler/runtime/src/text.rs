//! Text objects on the native target: UTF-8 bytes, and the functions of text.

mod base;
mod case;
mod chars;
mod make;
mod numbers;
mod pad;
mod split;
mod trim;

pub(crate) use base::{TOO_LONG, bytes, find, join, new, quote, quote_character, replace, string};
pub(crate) use case::{reverse, to_lower, to_upper};
pub(crate) use chars::{char_count, chars, from_bytes_array, from_chars, skip, take, text_bytes};
pub(crate) use make::{none, some_object};
pub(crate) use numbers::{char_code, char_from_code, is_decimal_number, is_whole_number};
pub(crate) use pad::{pad_end, pad_start, repeat};
pub(crate) use split::{join_parts, lines, split, split_first};
pub(crate) use trim::{trim_end, trim_start, without_end, without_start};
