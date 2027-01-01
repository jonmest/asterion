//! The functions of [`codes`] for the objects of a program.

use std::sync::atomic::{AtomicU64, Ordering};

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};

use crate::codes::{self, Alphabet};
use crate::text::written::Written;
use crate::text::{base, make};
use crate::{arrays, numbers};

/// An `Option` with an array of `length` bytes that `decode` fills, or `None`.
fn decoded_bytes(length: usize, decode: impl FnOnce(&mut [u64]) -> bool) -> u64 {
    let mut array = Own::new(u64::try_from(length).unwrap_or(u64::MAX), Kind::Numbers);
    let is_right = decode(array.words());
    if is_right {
        make::some_object(array.done())
    } else {
        objects::release(array.done());
        make::none()
    }
}

/// An array of `u8` in base64.
#[must_use]
pub fn to_base64(array: u64, alphabet: Alphabet) -> u64 {
    let words = arrays::words(array);
    let length = codes::base64_length(words.len(), alphabet);
    base::with_bytes(length, |out| {
        let _ = codes::base64_encode_words(words, alphabet, out);
    })
}

/// The bytes of a text in base64, as an `Option`.
#[must_use]
pub fn from_base64(text: u64) -> u64 {
    let source = base::bytes(text);
    let Some(length) = codes::base64_decoded_length(source) else {
        return make::none();
    };
    decoded_bytes(length, |out| codes::base64_decode_words(source, out))
}

/// An array of `u8` as digits of base 16.
#[must_use]
pub fn to_hex(array: u64) -> u64 {
    let words = arrays::words(array);
    let length = codes::hex_length(words.len());
    base::with_bytes(length, |out| {
        let _ = codes::hex_encode_words(words, out);
    })
}

/// The bytes that such digits stand for, as an `Option`.
#[must_use]
pub fn from_hex(text: u64) -> u64 {
    let source = base::bytes(text);
    let Some(length) = codes::hex_decoded_length(source) else {
        return make::none();
    };
    decoded_bytes(length, |out| codes::hex_decode_words(source, out))
}

/// The text with `%` codes for everything but letters of English, digits, and the signs of another text.
#[must_use]
pub fn to_percent(text: u64, signs: u64) -> u64 {
    let bytes = base::bytes(text);
    let mut out: Option<Written> = None;
    let room = bytes
        .len()
        .saturating_add(bytes.len() / 4)
        .saturating_add(8);
    let mut add = |part: &[u8]| {
        out.get_or_insert_with(|| Written::with_room(room))
            .add(part);
    };
    if !codes::percent_encoded_into(bytes, base::bytes(signs), &mut add) {
        return base::shared(text);
    }
    out.map_or_else(|| base::shared(text), Written::done)
}

/// Decodes the `%` codes of `text` into a new text, or gives `None` when nothing changes.
fn percent_written(text: u64, plus: u8) -> Option<Written> {
    let bytes = base::bytes(text);
    let mut out: Option<Written> = None;
    let mut add = |part: &[u8]| {
        out.get_or_insert_with(|| Written::with_room(bytes.len()))
            .add(part);
    };
    if !codes::percent_decoded_into(bytes, plus, &mut add) {
        return None;
    }
    out
}

/// The text that `%` codes stand for, with `plus` for each `+`. Bytes that are no UTF-8 become `U+FFFD`.
#[must_use]
pub fn from_percent(text: u64, plus: u64) -> u64 {
    let plus = u8::try_from(plus).unwrap_or(b'+');
    let Some(written) = percent_written(text, plus) else {
        return base::shared(text);
    };
    let object = written.done();
    if str::from_utf8(base::bytes(object)).is_ok() {
        return object;
    }
    let lossy = crate::text::from_bytes_lossy(base::bytes(object));
    objects::release(object);
    lossy
}

/// The text that `%` codes stand for, with each `+` as it is, as an `Option`: none if the bytes are no UTF-8.
#[must_use]
pub fn from_percent_exactly(text: u64) -> u64 {
    let Some(written) = percent_written(text, b'+') else {
        return make::some_object(base::shared(text));
    };
    let object = written.done();
    if str::from_utf8(base::bytes(object)).is_ok() {
        make::some_object(object)
    } else {
        objects::release(object);
        make::none()
    }
}

/// The text without the characters that mean something in HTML.
#[must_use]
pub fn to_html(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let mut out: Option<Written> = None;
    let room = bytes
        .len()
        .saturating_add(bytes.len() / 4)
        .saturating_add(16);
    let mut add = |part: &[u8]| {
        out.get_or_insert_with(|| Written::with_room(room))
            .add(part);
    };
    if !codes::html_escaped_into(bytes, &mut add) {
        return base::shared(text);
    }
    out.map_or_else(|| base::shared(text), Written::done)
}

/// What was found for the text of some static objects: its address with 1 for plain.
static PLAIN: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];

/// Whether text that begins in the content of HTML stays in it, with only tags that have no
/// attributes and no `script` or `style`.
#[must_use]
pub fn html_plain(text: u64) -> bool {
    let is_static = objects::count(text) == 0;
    let slot = usize::try_from((text >> 5) & 63).unwrap_or(0);
    if is_static {
        let found = PLAIN.get(slot).map(|entry| entry.load(Ordering::Relaxed));
        if let Some(word) = found
            && word & !1 == text
        {
            return word & 1 != 0;
        }
    }
    let plain = html_plain_scan(text);
    if is_static && let Some(entry) = PLAIN.get(slot) {
        entry.store(text | u64::from(plain), Ordering::Relaxed);
    }
    plain
}

/// Whether text in the content of HTML stays in it with only plain tags.
fn html_plain_scan(text: u64) -> bool {
    let bytes = base::bytes(text);
    let mut index = 0;
    while let Some(rest) = bytes.get(index..) {
        let Some(offset) = rest.iter().position(|byte| *byte == b'<') else {
            return true;
        };
        let after = index.saturating_add(offset).saturating_add(1);
        let Some(&code) = bytes.get(after) else {
            return false;
        };
        let next = if code == b'!' || code == b'?' {
            declaration_end(bytes, after, code)
        } else {
            plain_tag_end(bytes, after, code)
        };
        let Some(next) = next else {
            return false;
        };
        index = next;
    }
    true
}

/// Where a declaration or an instruction ends, if it is one, as after `<!` or `<?`.
fn declaration_end(bytes: &[u8], after: usize, code: u8) -> Option<usize> {
    let comment = code == b'!'
        && bytes
            .get(after..)
            .is_some_and(|rest| rest.starts_with(b"!--"));
    if comment {
        return None;
    }
    let start = after.checked_add(1)?;
    let close = bytes.get(start..)?.iter().position(|byte| *byte == b'>')?;
    start.checked_add(close)?.checked_add(1)
}

/// Where a tag ends, if it has no attributes and is no `script` or `style`.
fn plain_tag_end(bytes: &[u8], after: usize, code: u8) -> Option<usize> {
    let closing = code == b'/';
    let mut start = after;
    if closing {
        start = start.checked_add(1)?;
        let letter = bytes.get(start)?;
        if !letter.is_ascii_alphabetic() {
            return None;
        }
    } else if !code.is_ascii_alphabetic() {
        return None;
    }
    // Only plain names are recognized here; anything else goes to the state machine.
    let mut end = start;
    let mut letter = false;
    while let Some(&byte) = bytes.get(end) {
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' {
            letter = true;
            end = end.checked_add(1)?;
        } else {
            break;
        }
    }
    if !letter || bytes.get(end) != Some(&b'>') {
        return None;
    }
    let name = bytes.get(start..end).unwrap_or_default();
    if !closing && is_code_name(name) {
        return None;
    }
    end.checked_add(1)
}

/// Whether a tag name is `script` or `style`, in either case.
fn is_code_name(name: &[u8]) -> bool {
    let is = |word: &[u8]| {
        name.len() == word.len()
            && name
                .iter()
                .zip(word)
                .all(|(letter, wanted)| (*letter | 0x20) == *wanted)
    };
    is(b"script") || is(b"style")
}

/// The digits of a number in a base from 2 to 36.
#[must_use]
pub fn in_base(number: u64, base: u64) -> u64 {
    base::from_ascii(numbers::digits_in_base(number, base).as_bytes())
}

/// The digits of a number in a base from 2 to 36, with a `-` before them if it is negative.
#[must_use]
pub fn in_base_signed(number: u64, base: u64, negative: bool) -> u64 {
    base::from_ascii(numbers::digits_in_base_signed(number, base, negative).as_bytes())
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{from_percent, from_percent_exactly, html_plain};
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

    // [PRG-101]
    #[test]
    fn plain_content_is_only_text_and_plain_tags() {
        for (input, plain) in [
            ("", true),
            ("hello & goodbye", true),
            ("text > more", true),
            ("<p>hello</p>", true),
            ("<P>hello</P>", true),
            ("<p><b>hi</b></p>", true),
            ("<x1><a-b>hi</a-b></x1>", true),
            ("<!doctype html>\n<p>hi</p>", true),
            ("<?xml ?>", true),
            ("<script>", false),
            ("<SCRIPT>x</SCRIPT>", false),
            ("<style>", false),
            ("<STYLE>x</STYLE>", false),
            ("<!-- x -->", false),
            ("<p class=\"x\">", false),
            ("<p title=x>", false),
            ("<p/>", false),
            ("<p", false),
            ("<", false),
            ("a <", false),
            ("</p", false),
            ("1 < 2", false),
            ("<1a>", false),
            ("<foo:bar>", false),
        ] {
            let text = base::new(input);
            assert_eq!(html_plain(text), plain, "{input:?}");
            objects::release(text);
        }
        let held = base::new("<p>static</p>");
        objects::make_static(held);
        assert!(html_plain(held));
        assert!(html_plain(held));
    }
}
