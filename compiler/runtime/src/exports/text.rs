//! What compiled code calls for text and characters.

use std::cmp::Ordering;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::failure;
use asterion_runtime_values::codes::Alphabet;
use asterion_runtime_values::text;

pub(crate) extern "C" fn ast_text_join(left: u64, right: u64) -> u64 {
    text::join_all([left, right])
}

pub(crate) extern "C" fn ast_text_append_owned(text: u64, more: u64) -> u64 {
    text::append_owned(text, more)
}

pub(crate) extern "C" fn ast_text_join_three(first: u64, second: u64, third: u64) -> u64 {
    text::join_all([first, second, third])
}

pub(crate) extern "C" fn ast_text_join_six(
    first: u64,
    second: u64,
    third: u64,
    fourth: u64,
    fifth: u64,
    sixth: u64,
) -> u64 {
    text::join_all([first, second, third, fourth, fifth, sixth])
}

pub(crate) extern "C" fn ast_char_text(code: u64) -> u64 {
    let character = u32::try_from(code).ok().and_then(char::from_u32);
    let mut buffer = [0; 4];
    text::new(
        character
            .unwrap_or(char::REPLACEMENT_CHARACTER)
            .encode_utf8(&mut buffer),
    )
}

pub(crate) extern "C" fn ast_text_equal(left: u64, right: u64) -> u64 {
    u64::from(text::bytes(left) == text::bytes(right))
}

pub(crate) extern "C" fn ast_text_compare(left: u64, right: u64) -> u64 {
    match text::bytes(left).cmp(text::bytes(right)) {
        Ordering::Less => u64::MAX,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

pub(crate) extern "C" fn ast_text_contains(text: u64, part: u64) -> u64 {
    u64::from(text::find(text::as_str(text), text::as_str(part)).is_some())
}

pub(crate) extern "C" fn ast_text_starts_with(text: u64, part: u64) -> u64 {
    u64::from(text::bytes(text).starts_with(text::bytes(part)))
}

pub(crate) extern "C" fn ast_text_ends_with(text: u64, part: u64) -> u64 {
    u64::from(text::bytes(text).ends_with(text::bytes(part)))
}

pub(crate) extern "C" fn ast_text_find(text: u64, part: u64) -> u64 {
    match text::find(text::as_str(text), text::as_str(part)) {
        Some(at) => u64::try_from(at).unwrap_or(u64::MAX),
        None => u64::MAX,
    }
}

pub(crate) extern "C" fn ast_text_rfind(text: u64, part: u64) -> u64 {
    match text::rfind(text::as_str(text), text::as_str(part)) {
        Some(at) => u64::try_from(at).unwrap_or(u64::MAX),
        None => u64::MAX,
    }
}

pub(crate) extern "C" fn ast_text_replace(text: u64, part: u64, by: u64) -> u64 {
    text::replace(text, part, by)
}

pub(crate) extern "C" fn ast_quote(text: u64) -> u64 {
    text::quote_text(text)
}

pub(crate) extern "C" fn ast_quote_character(code: u64) -> u64 {
    let character = u32::try_from(code).ok().and_then(char::from_u32);
    text::quote_character_text(character.unwrap_or(char::REPLACEMENT_CHARACTER))
}

pub(crate) extern "C" fn ast_text_split(text: u64, separator: u64) -> u64 {
    text::split(text, separator)
}

pub(crate) extern "C" fn ast_text_split_first(text: u64, separator: u64) -> u64 {
    text::split_first(text, separator)
}

pub(crate) extern "C" fn ast_text_split_last(text: u64, separator: u64) -> u64 {
    text::split_last(text, separator)
}

pub(crate) extern "C" fn ast_text_lines(text: u64) -> u64 {
    text::lines(text)
}

pub(crate) extern "C" fn ast_text_words(text: u64) -> u64 {
    text::words(text)
}

pub(crate) extern "C" fn ast_text_trim_start(text: u64) -> u64 {
    text::trim_start(text)
}

pub(crate) extern "C" fn ast_text_trim_end(text: u64) -> u64 {
    text::trim_end(text)
}

pub(crate) extern "C" fn ast_text_trim(text: u64) -> u64 {
    text::trim(text)
}

pub(crate) extern "C" fn ast_text_join_parts(separator: u64, parts: u64) -> Pair {
    long_text(text::join_parts(separator, parts))
}

pub(crate) extern "C" fn ast_text_repeat(text: u64, count: u64) -> Pair {
    long_text(text::repeat(text, count))
}

/// New text, or a panic if it would have been too long (TYP-62), which comes back only inside
/// `catch_panic`.
fn long_text(made: Option<u64>) -> Pair {
    match made {
        Some(value) => Pair { value, status: 0 },
        None => failure::raised(text::TOO_LONG),
    }
}

pub(crate) extern "C" fn ast_json_text(json: u64) -> u64 {
    text::json_text(json)
}

pub(crate) extern "C" fn ast_text_json_escaped(text: u64) -> u64 {
    text::json_escaped(text)
}

pub(crate) extern "C" fn ast_text_append_json_escaped(text: u64, value: u64) -> u64 {
    text::append_json_escaped(text, value)
}

pub(crate) extern "C" fn ast_text_append_i64(text: u64, number: u64) -> u64 {
    text::append_i64(text, number)
}

pub(crate) extern "C" fn ast_text_append_u64(text: u64, number: u64) -> u64 {
    text::append_u64(text, number)
}

pub(crate) extern "C" fn ast_text_append_f64(text: u64, number: u64) -> u64 {
    text::append_f64(text, number)
}

pub(crate) extern "C" fn ast_text_unit(text: u64, at: u64) -> u64 {
    text::unit(text, at)
}

pub(crate) extern "C" fn ast_text_part(text: u64, from: u64, to: u64) -> u64 {
    text::part(text, from, to)
}

pub(crate) extern "C" fn ast_text_until(text: u64, at: u64, marks: u64) -> u64 {
    text::until(text, at, marks)
}

pub(crate) extern "C" fn ast_text_stands_at(text: u64, at: u64, other: u64) -> u64 {
    u64::from(text::stands_at(text, at, other))
}

pub(crate) extern "C" fn ast_text_to_upper(text: u64) -> u64 {
    text::to_upper(text)
}

pub(crate) extern "C" fn ast_text_to_lower(text: u64) -> u64 {
    text::to_lower(text)
}

pub(crate) extern "C" fn ast_text_char_count(text: u64) -> u64 {
    text::char_count(text)
}

pub(crate) extern "C" fn ast_text_take(text: u64, count: u64) -> u64 {
    text::take(text, count)
}

pub(crate) extern "C" fn ast_text_skip(text: u64, count: u64) -> u64 {
    text::skip(text, count)
}

pub(crate) extern "C" fn ast_text_pad_start(text: u64, count: u64, fill: u64) -> Pair {
    long_text(text::pad_start(text, count, fill))
}

pub(crate) extern "C" fn ast_text_pad_end(text: u64, count: u64, fill: u64) -> Pair {
    long_text(text::pad_end(text, count, fill))
}

pub(crate) extern "C" fn ast_text_without_start(text: u64, start: u64) -> u64 {
    text::without_start(text, start)
}

pub(crate) extern "C" fn ast_text_without_end(text: u64, end: u64) -> u64 {
    text::without_end(text, end)
}

pub(crate) extern "C" fn ast_text_chars(text: u64) -> u64 {
    text::chars(text)
}

pub(crate) extern "C" fn ast_text_from_chars(characters: u64) -> u64 {
    text::from_chars(characters)
}

pub(crate) extern "C" fn ast_text_bytes(text: u64) -> u64 {
    text::text_bytes(text)
}

pub(crate) extern "C" fn ast_text_from_bytes(bytes: u64) -> u64 {
    text::from_bytes_array(bytes)
}

pub(crate) extern "C" fn ast_text_from_bytes_part(bytes: u64, from: u64, to: u64) -> u64 {
    text::from_bytes_part(bytes, from, to)
}

pub(crate) extern "C" fn ast_bytes_to_base64(bytes: u64, for_url: u64) -> u64 {
    let alphabet = if for_url == 1 {
        Alphabet::OfUrl
    } else {
        Alphabet::Usual
    };
    text::to_base64(bytes, alphabet)
}

pub(crate) extern "C" fn ast_bytes_from_base64(text: u64) -> u64 {
    text::from_base64(text)
}

pub(crate) extern "C" fn ast_bytes_to_hex(bytes: u64) -> u64 {
    text::to_hex(bytes)
}

pub(crate) extern "C" fn ast_bytes_from_hex(text: u64) -> u64 {
    text::from_hex(text)
}

pub(crate) extern "C" fn ast_text_to_percent(text: u64, signs: u64) -> u64 {
    text::to_percent(text, signs)
}

pub(crate) extern "C" fn ast_text_from_percent(text: u64, plus: u64) -> u64 {
    text::from_percent(text, plus)
}

pub(crate) extern "C" fn ast_text_from_percent_exactly(text: u64) -> u64 {
    text::from_percent_exactly(text)
}

pub(crate) extern "C" fn ast_text_to_html(text: u64) -> u64 {
    text::to_html(text)
}

pub(crate) extern "C" fn ast_text_html_plain(text: u64) -> u64 {
    u64::from(text::html_plain(text))
}

pub(crate) extern "C" fn ast_digits_in_base(number: u64, base: u64) -> u64 {
    text::in_base(number, base)
}

pub(crate) extern "C" fn ast_digits_in_base_signed(number: u64, base: u64, negative: u64) -> u64 {
    text::in_base_signed(number, base, negative != 0)
}

pub(crate) extern "C" fn ast_char_is_letter(code: u64) -> u64 {
    text::char_is_letter(code)
}

pub(crate) extern "C" fn ast_is_whole_number(text: u64) -> u64 {
    text::is_whole_number(text)
}

pub(crate) extern "C" fn ast_is_decimal_number(text: u64) -> u64 {
    text::is_decimal_number(text)
}
