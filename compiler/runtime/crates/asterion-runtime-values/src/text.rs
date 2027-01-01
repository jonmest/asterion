//! Text objects on the native target: UTF-8 bytes, and the functions of text.

mod base;
mod case;
mod chars;
mod coded;
mod held;
mod json;
mod make;
mod numbers;
mod pad;
mod split;
mod trim;
mod units;
mod written;

pub use base::{
    TOO_LONG, append_owned, as_str, bytes, find, from_ascii, join_all, new, replace, rfind, string,
};
pub use case::{to_lower, to_upper};
pub use chars::{
    char_count, chars, from_bytes_array, from_bytes_lossy, from_bytes_part, from_chars, skip,
    take, text_bytes,
};
pub use coded::{
    from_base64, from_hex, from_percent, from_percent_exactly, html_plain, in_base, in_base_signed,
    to_base64, to_hex, to_html, to_percent,
};
pub use held::HeldText;
pub use json::{append_json_escaped, escape_json, json_escaped, json_text};
pub use make::{none, some_object};
pub use numbers::{
    append_f64, append_i64, append_u64, char_is_letter, is_decimal_number, is_whole_number,
};
pub use pad::{pad_end, pad_start, repeat};
pub use split::{join_parts, lines, split, split_first, split_last, words};
pub use trim::{trim, trim_end, trim_start, without_end, without_start};
pub use units::{part, stands_at, unit, until};
pub use written::{quote, quote_character, quote_character_text, quote_text};
