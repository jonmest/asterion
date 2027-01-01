//! The functions of [`codes`] for the objects of a program.

use crate::codes::{self, Alphabet};
use crate::text::{base, make};
use crate::{bytes, numbers};

/// An array of `u8` in base64.
#[must_use]
pub fn to_base64(array: u64, alphabet: Alphabet) -> u64 {
    base::from_bytes(&codes::to_base64(&bytes::to_vec(array), alphabet))
}

/// The bytes of a text in base64, as an `Option`.
#[must_use]
pub fn from_base64(text: u64) -> u64 {
    option_of(codes::from_base64(base::bytes(text)))
}

/// An array of `u8` as digits of base 16.
#[must_use]
pub fn to_hex(array: u64) -> u64 {
    base::from_bytes(&codes::to_hex(&bytes::to_vec(array)))
}

/// The bytes that such digits stand for, as an `Option`.
#[must_use]
pub fn from_hex(text: u64) -> u64 {
    option_of(codes::from_hex(base::bytes(text)))
}

fn option_of(bytes: Option<Vec<u8>>) -> u64 {
    match bytes {
        Some(bytes) => make::some_object(bytes::array(&bytes)),
        None => make::none(),
    }
}

/// The text with `%` codes for everything but letters of English, digits, and the signs of another text.
#[must_use]
pub fn to_percent(text: u64, signs: u64) -> u64 {
    changed(
        text,
        codes::percent_encoded(base::bytes(text), base::bytes(signs)),
    )
}

/// The text that `%` codes stand for, with `plus` for each `+`. Bytes that are no UTF-8 become `U+FFFD`.
#[must_use]
pub fn from_percent(text: u64, plus: u64) -> u64 {
    let plus = u8::try_from(plus).unwrap_or(b'+');
    match codes::percent_decoded(base::bytes(text), plus) {
        Some(bytes) => base::new(&String::from_utf8_lossy(&bytes)),
        None => base::shared(text),
    }
}

/// The text that `%` codes stand for, with each `+` as it is, as an `Option`: none if the bytes are no UTF-8.
#[must_use]
pub fn from_percent_exactly(text: u64) -> u64 {
    let Some(bytes) = codes::percent_decoded(base::bytes(text), b'+') else {
        return make::some_object(base::shared(text));
    };
    match str::from_utf8(&bytes) {
        Ok(text) => make::some_object(base::new(text)),
        Err(_) => make::none(),
    }
}

/// The text without the characters that mean something in HTML.
#[must_use]
pub fn to_html(text: u64) -> u64 {
    changed(text, codes::html_escaped(base::bytes(text)))
}

/// A new text with these bytes, which are UTF-8, or the text itself if nothing changes.
fn changed(text: u64, bytes: Option<Vec<u8>>) -> u64 {
    bytes.map_or_else(|| base::shared(text), |bytes| base::from_bytes(&bytes))
}

/// The digits of a number in a base from 2 to 36.
#[must_use]
pub fn in_base(number: u64, base: u64) -> u64 {
    base::new(numbers::digits_in_base(number, base).as_str())
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{from_percent, from_percent_exactly};
    use crate::text::base;
    use crate::values;

    // [PRG-21]
    #[test]
    fn codes_that_are_no_text_are_none_or_replaced() {
        for (text, replaced, exact) in [
            ("a", "a", Some("a")),
            ("a%2Fb+%c3%A9%", "a/b+é%", Some("a/b+é%")),
            ("%C3", "\u{fffd}", None),
            ("é%A9", "é\u{fffd}", None),
            ("%F0%9F%98%80", "😀", Some("😀")),
        ] {
            let text = base::new(text);
            let made = from_percent(text, u64::from(b'+'));
            assert_eq!(base::string(made), replaced);
            let found = from_percent_exactly(text);
            // The first variant of `Option` is `Some`.
            assert_eq!(values::tag(found) == 0, exact.is_some());
            let inside = exact.map(|_| base::string(objects::field(found, 0)));
            assert_eq!(inside.as_deref(), exact);
            for object in [text, made, found] {
                objects::release(object);
            }
        }
    }
}
