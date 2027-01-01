//! A text that is written part by part, in the object where it stays.

use std::fmt;

use asterion_abi::{LENGTH, SHAPE, TEXT_BYTES};
use asterion_runtime_objects::{memory, objects, upward};

use crate::text::base::{self, TOO_LONG};

/// How many bytes come before those of a text: its count, its shape, and its length.
const HEAD: usize = size_of::<[u64; 3]>();

/// The room of the first object. With what is before its bytes, it is a block of 128 bytes.
const FIRST_ROOM: usize = 128 - HEAD;

/// A text that is not whole yet, so nobody else has it. What is added is copied once, and again only when the text needs
/// a larger object, which is each time at least twice as large.
#[derive(Debug)]
pub(crate) struct Written {
    text: u64,
    length: usize,
    room: usize,
}

impl Written {
    /// An empty one.
    pub(crate) fn new() -> Written {
        Written::with_room(FIRST_ROOM)
    }

    /// An empty one with room for this many bytes.
    pub(crate) fn with_room(room: usize) -> Written {
        let Some(text) = u64::try_from(room).ok().and_then(base::try_text) else {
            upward::panic(TOO_LONG)
        };
        Written {
            text,
            length: 0,
            room,
        }
    }

    /// Adds bytes. All of them together have to be UTF-8 at the end.
    #[inline]
    pub(crate) fn add(&mut self, bytes: &[u8]) {
        if bytes.len() > self.room - self.length {
            self.grow(bytes.len());
        }
        base::put(self.text, self.length, bytes);
        self.length += bytes.len();
    }

    /// Adds `length` bytes, which `write` fills, without a temporary slice in between.
    pub(crate) fn add_with(&mut self, length: usize, write: impl FnOnce(&mut [u8])) {
        if length > self.room.saturating_sub(self.length) {
            self.grow(length);
        }
        let end = self.length.saturating_add(length);
        let bytes = memory::bytes_mut(self.text, TEXT_BYTES, self.room);
        if let Some(place) = bytes.get_mut(self.length..end) {
            write(place);
        }
        self.length = end;
    }

    /// Moves to a larger object, with room for `more` bytes after those that are there.
    #[cold]
    fn grow(&mut self, more: usize) {
        let doubled = self.room.saturating_add(HEAD).saturating_mul(2) - HEAD;
        let needed = self.length.saturating_add(more);
        // Something comes after a long part as well, if only a sign that ends it.
        let least = needed.saturating_add(needed / 8);
        let mut larger = Written::with_room(least.max(doubled));
        larger.add(self.bytes());
        objects::release(self.text);
        *self = larger;
    }

    fn bytes(&self) -> &[u8] {
        memory::bytes(self.text, TEXT_BYTES, self.length)
    }

    /// The text. It keeps the room that is left for what is added to it later, unless that is more than all the rest.
    pub(crate) fn done(self) -> u64 {
        if self.room == 0 {
            return self.text;
        }
        if (self.length + HEAD) * 2 <= self.room + HEAD {
            let text = base::from_bytes(self.bytes());
            objects::release(self.text);
            return text;
        }
        // A text of 4 GiB does not say what room it has.
        let room = u32::try_from(self.room).unwrap_or(0);
        memory::write(self.text, SHAPE, base::text_shape(room));
        let length = u64::try_from(self.length).unwrap_or(u64::MAX);
        memory::write(self.text, LENGTH, length);
        self.text
    }
}

/// The text with every copy of `part`, which is not empty, changed to `by`, from the left.
pub(crate) fn replace(text: u64, part: &str, by: &[u8]) -> u64 {
    if part.is_empty() {
        return base::shared(text);
    }
    let source = base::as_str(text);
    let Some(first) = base::find(source, part) else {
        return base::shared(text);
    };
    let room = source
        .len()
        .saturating_sub(part.len())
        .saturating_add(by.len());
    let mut written = Written::with_room(room);
    let bytes = source.as_bytes();
    let mut start = 0usize;
    let mut found = Some(first);
    while let Some(offset) = found {
        let end = start.saturating_add(offset);
        if let Some(prefix) = bytes.get(start..end) {
            written.add(prefix);
        }
        written.add(by);
        start = end.saturating_add(part.len());
        found = source.get(start..).and_then(|rest| base::find(rest, part));
    }
    if let Some(rest) = bytes.get(start..) {
        written.add(rest);
    }
    written.done()
}

/// Text as it is written in code: in quotes, with `\n`, `\r`, `\t`, `\"`, `\\`, and `\${`
/// escaped, and every other control character as `\u{..}`, and so are the signs that turn text around,
/// which code cannot have as they are (LEX-26).
#[must_use]
pub fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len().saturating_add(2));
    quoted.push('"');
    escaped_into(&mut quoted, text);
    quoted.push('"');
    quoted
}

/// A character as it is written in code, in single quotes.
#[must_use]
pub fn quote_character(character: char) -> String {
    match character {
        '"' => "'\"'".to_owned(),
        '\'' => "'\\''".to_owned(),
        other => {
            let mut buffer = [0u8; 4];
            let mut quoted = String::with_capacity(10);
            quoted.push('\'');
            escaped_into(&mut quoted, other.encode_utf8(&mut buffer));
            quoted.push('\'');
            quoted
        }
    }
}

/// The text of `text`, quoted as it is written in code, in a new text.
#[must_use]
pub fn quote_text(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let mut quoted = Written::with_room(bytes.len().saturating_add(2));
    quoted.add(b"\"");
    escape_text_into(&mut quoted, text);
    quoted.add(b"\"");
    quoted.done()
}

/// The text of `character`, quoted as it is written in code, in a new text.
#[must_use]
pub fn quote_character_text(character: char) -> u64 {
    match character {
        '"' => base::from_ascii(b"'\"'"),
        '\'' => base::from_ascii(b"'\\''"),
        other => {
            let mut buffer = [0u8; 4];
            let encoded = other.encode_utf8(&mut buffer);
            let mut quoted = Written::with_room(encoded.len().saturating_add(2));
            quoted.add(b"'");
            escaped_into_written(&mut quoted, encoded);
            quoted.add(b"'");
            quoted.done()
        }
    }
}

fn turns_text(character: char) -> bool {
    matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn escaped(character: char, next: Option<char>) -> bool {
    match character {
        '\n' | '\r' | '\t' | '"' | '\\' => true,
        '$' => next == Some('{'),
        other => other.is_control() || turns_text(other),
    }
}

fn escaped_into(quoted: &mut String, text: &str) {
    let mut start = 0usize;
    let mut characters = text.char_indices().peekable();
    while let Some((at, character)) = characters.next() {
        let next = characters.peek().map(|(_, next)| *next);
        if !escaped(character, next) {
            continue;
        }
        if at > start
            && let Some(run) = text.get(start..at)
        {
            quoted.push_str(run);
        }
        match character {
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '$' if next == Some('{') => quoted.push_str("\\$"),
            control => {
                fmt::Write::write_fmt(quoted, format_args!("\\u{{{:x}}}", u32::from(control))).ok();
            }
        }
        start = at.saturating_add(character.len_utf8());
    }
    if start < text.len()
        && let Some(run) = text.get(start..)
    {
        quoted.push_str(run);
    }
}

/// Escapes `text`, which is UTF-8, into a text that is being written.
fn escape_text_into(out: &mut Written, text: u64) {
    escaped_into_written(out, base::as_str(text));
}

fn escaped_into_written(out: &mut Written, text: &str) {
    let mut start = 0usize;
    let mut characters = text.char_indices().peekable();
    while let Some((at, character)) = characters.next() {
        let next = characters.peek().map(|(_, next)| *next);
        if !escaped(character, next) {
            continue;
        }
        if at > start
            && let Some(run) = text.get(start..at)
        {
            out.add(run.as_bytes());
        }
        match character {
            '\n' => out.add(b"\\n"),
            '\r' => out.add(b"\\r"),
            '\t' => out.add(b"\\t"),
            '"' => out.add(b"\\\""),
            '\\' => out.add(b"\\\\"),
            '$' if next == Some('{') => out.add(b"\\$"),
            control => {
                out.add(b"\\u{");
                add_hex(out, u32::from(control));
                out.add(b"}");
            }
        }
        start = at.saturating_add(character.len_utf8());
    }
    if start < text.len()
        && let Some(run) = text.get(start..)
    {
        out.add(run.as_bytes());
    }
}

/// Adds `code` in hexadecimal with small letters.
fn add_hex(out: &mut Written, code: u32) {
    let mut digits = [b'0'; 8];
    let mut at = digits.len();
    let mut left = code;
    loop {
        at -= 1;
        let nibble = left & 15;
        let digit = if nibble < 10 {
            b'0' + u8::try_from(nibble).unwrap_or(0)
        } else {
            b'a' + u8::try_from(nibble - 10).unwrap_or(0)
        };
        if let Some(place) = digits.get_mut(at) {
            *place = digit;
        }
        left >>= 4;
        if left == 0 {
            break;
        }
    }
    out.add(digits.get(at..).unwrap_or_default());
}

#[cfg(test)]
mod tests {
    use asterion_abi::TEXT_BYTES;
    use asterion_runtime_objects::objects;

    use super::{HEAD, Written, quote, quote_character, quote_character_text, quote_text};
    use crate::text::{append_owned, as_str, new};

    // [TYP-62]
    #[test]
    fn what_is_added_stays_in_its_order_while_the_text_grows() {
        for count in [0, 1, 39, 40, 41, 103, 104, 105, 1000, 5000] {
            let mut written = Written::new();
            let mut expected = String::new();
            for number in 0..count {
                let part = if number % 7 == 0 { "é" } else { "a" };
                written.add(part.as_bytes());
                expected.push_str(part);
            }
            let text = written.done();
            assert_eq!(as_str(text), expected);
            objects::release(text);
        }
    }

    // [TYP-62]
    #[test]
    fn a_part_that_is_larger_than_twice_the_text_has_room() {
        let mut written = Written::with_room(0);
        written.add(b"a");
        written.add(&[b'b'; 3000]);
        let text = written.done();
        assert_eq!(as_str(text), format!("a{}", "b".repeat(3000)));
        objects::release(text);
    }

    // [LEX-26]
    #[test]
    fn text_is_quoted_as_it_is_written_in_code() {
        assert_eq!(
            quote("a\"b\\c\n${x}$y\u{1}"),
            "\"a\\\"b\\\\c\\n\\${x}$y\\u{1}\""
        );
        assert_eq!(
            quote("\u{202a}\u{202e}\u{2066}\u{2069}\u{200f}"),
            "\"\\u{202a}\\u{202e}\\u{2066}\\u{2069}\u{200f}\""
        );
        assert_eq!(quote_character('\u{202e}'), "'\\u{202e}'");
        assert_eq!(quote_character('\''), "'\\''");
        assert_eq!(quote_character('"'), "'\"'");
        assert_eq!(quote_character('\t'), "'\\t'");
        for (input, quoted, character) in [
            ("a\"b\n\u{1}", "\"a\\\"b\\n\\u{1}\"", '\u{1}'),
            ("\u{202e}", "\"\\u{202e}\"", '\u{202e}'),
        ] {
            let text = new(input);
            let made = quote_text(text);
            assert_eq!(as_str(made), quoted);
            let one = quote_character_text(character);
            assert_eq!(as_str(one), quote_character(character));
            for object in [text, made, one] {
                objects::release(object);
            }
        }
        for input in [
            "plain text with é and 😀",
            "start \" middle \\ end\n\u{1}tail",
            "$x ${y} $ {z}",
            "\u{202a}abc\u{2069}",
        ] {
            let text = new(input);
            let made = quote_text(text);
            assert_eq!(as_str(made), quote(input));
            objects::release(text);
            objects::release(made);
        }
    }

    // [TYP-92]
    #[test]
    fn the_room_that_is_left_is_used_and_not_passed() {
        let mut written = Written::new();
        written.add(&[b'a'; 100]);
        let text = written.done();
        let more = new("bcde");
        let same = append_owned(text, more);
        assert_eq!(same, text);
        let other = append_owned(same, more);
        assert_ne!(other, same);
        assert_eq!(as_str(other), format!("{}bcdebcde", "a".repeat(100)));
        assert_eq!(usize::try_from(TEXT_BYTES), Ok(HEAD));
        for object in [other, more] {
            objects::release(object);
        }
    }
}
