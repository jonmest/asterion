//! JSON as text (TYP-26): the escapes of a string of JSON, and a whole `Value` of `std/encoding`
//! written where it stays.

use std::fmt::{self, Write as _};

use asterion_abi::NumberType;
use asterion_runtime_objects::objects;

use super::base;
use super::written::Written;
use crate::arrays;
use crate::bytes;
use crate::codes::{self, Alphabet};
use crate::numbers;

/// The tags of the variants of `Value`, in the order of their declaration in `std/encoding/value`.
const NULL: u16 = 0;
const BOOLEAN: u16 = 1;
const NUMBER: u16 = 2;
const TEXT: u16 = 3;
const BYTES: u16 = 4;
const MOMENT: u16 = 5;
const LIST: u16 = 6;
const OBJECT: u16 = 7;

/// The tags of the variants of `Number`, in the order of their declaration in
/// `std/encoding/number`.
const WHOLE: u16 = 0;
const BINARY: u16 = 1;

/// Whether a byte of a string of JSON needs an escape.
fn needs_escape(byte: u8) -> bool {
    NEEDS_ESCAPE
        .get(usize::from(byte))
        .copied()
        .unwrap_or(false)
}

/// Which bytes of a string of JSON need an escape.
const NEEDS_ESCAPE: [bool; 256] = {
    let mut table = [false; 256];
    let mut rest: &mut [bool] = &mut table;
    let mut byte = 0u8;
    while let [place, after @ ..] = rest {
        *place = byte < 32 || byte == b'"' || byte == b'\\';
        rest = after;
        byte = byte.wrapping_add(1);
    }
    table
};

/// The text with the escapes that a string of JSON needs: `\"`, `\\`, `\n`, `\r`, `\t`, and `\u00`
/// with two small hex digits for each other character before the space. A text that needs none is
/// given back itself, so that writing JSON copies it only once.
#[must_use]
pub fn json_escaped(text: u64) -> u64 {
    let bytes = base::bytes(text);
    let Some(first) = bytes.iter().position(|byte| needs_escape(*byte)) else {
        objects::retain(text);
        return text;
    };
    let mut escaped = Written::with_room(bytes.len() + 8);
    escaped.add(bytes.get(..first).unwrap_or_default());
    escape_json(bytes.get(first..).unwrap_or_default(), |part| {
        escaped.add(part)
    });
    escaped.done()
}

/// Adds `bytes`, which are UTF-8, with the escapes of a string of JSON.
fn escape_into(out: &mut Written, bytes: &[u8]) {
    escape_json(bytes, |part| out.add(part));
}

/// Adds to `text`, which it takes over, the text `value` in quotes, with the escapes of a string of
/// JSON.
#[must_use]
pub fn append_json_escaped(text: u64, value: u64) -> u64 {
    let bytes = base::bytes(value);
    let first = bytes.iter().position(|byte| needs_escape(*byte));
    let length = match first {
        Some(first) => {
            let mut length = bytes.len().saturating_add(2);
            for &byte in bytes.get(first..).unwrap_or_default() {
                length = length.saturating_add(match byte {
                    b'"' | b'\\' | b'\n' | b'\r' | b'\t' => 1,
                    0..=31 => 5,
                    _ => 0,
                });
            }
            length
        }
        None => bytes.len().saturating_add(2),
    };
    let mut out = base::Appending::new(text, length, text != value);
    out.add(b"\"");
    match first {
        Some(first) => {
            out.add(bytes.get(..first).unwrap_or_default());
            escape_json(bytes.get(first..).unwrap_or_default(), |part| out.add(part));
        }
        None => out.add(bytes),
    }
    out.add(b"\"");
    out.done()
}

/// Gives `bytes`, which are UTF-8, to `add` with the escapes of a string of JSON, part by part.
pub fn escape_json(bytes: &[u8], mut add: impl FnMut(&[u8])) {
    let mut rest = bytes;
    while let Some(next) = rest.iter().position(|byte| needs_escape(*byte)) {
        let (plain, marked) = rest.split_at(next);
        add(plain);
        let Some((&byte, after)) = marked.split_first() else {
            return;
        };
        match byte {
            b'"' => add(b"\\\""),
            b'\\' => add(b"\\\\"),
            b'\n' => add(b"\\n"),
            b'\r' => add(b"\\r"),
            b'\t' => add(b"\\t"),
            _ => add(&[b'\\', b'u', b'0', b'0', hex(byte / 16), hex(byte % 16)]),
        }
        rest = after;
    }
    add(rest);
}

/// The small hex digit of a number below 16.
fn hex(digit: u8) -> u8 {
    if digit < 10 {
        b'0' + digit
    } else {
        b'a' + digit - 10
    }
}

/// A list or an object that is being written, and the next element of it.
enum Frame {
    List { array: u64, next: u64, count: u64 },
    Object { fields: u64, next: u64, count: u64 },
}

/// `json_text(value)`: the value as text without spaces, written into the object where it stays: the fields of an
/// object in their order, a number with the digits that it has, and bytes in base64. Lists and objects inside each other are written without recursion, however deep they are.
#[must_use]
pub fn json_text(json: u64) -> u64 {
    let mut out = Written::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut pending = Some(json);
    loop {
        if let Some(value) = pending.take() {
            match tag(value) {
                NULL => out.add(b"null"),
                BOOLEAN if objects::field(value, 0) != 0 => out.add(b"true"),
                BOOLEAN => out.add(b"false"),
                NUMBER => number_into(&mut out, objects::field(value, 0)),
                BYTES => base64_into(&mut out, objects::field(value, 0)),
                TEXT | MOMENT => {
                    out.add(b"\"");
                    escape_into(&mut out, base::bytes(objects::field(value, 0)));
                    out.add(b"\"");
                }
                LIST => {
                    let items = objects::field(value, 0);
                    let count = arrays::length(items);
                    out.add(b"[");
                    if count == 0 {
                        out.add(b"]");
                    } else {
                        stack.push(Frame::List {
                            array: items,
                            next: 1,
                            count,
                        });
                        pending = Some(arrays::element(items, 0));
                    }
                }
                OBJECT => {
                    let fields = objects::field(value, 0);
                    let count = arrays::length(fields);
                    out.add(b"{");
                    if count == 0 {
                        out.add(b"}");
                    } else {
                        let field = arrays::element(fields, 0);
                        field_into(&mut out, field);
                        stack.push(Frame::Object {
                            fields,
                            next: 1,
                            count,
                        });
                        pending = Some(objects::field(field, 1));
                    }
                }
                _ => {}
            }
            continue;
        }

        let Some(frame) = stack.last_mut() else {
            break;
        };
        match frame {
            Frame::List { array, next, count } => {
                if *next < *count {
                    out.add(b",");
                    let position = *next;
                    *next = next.saturating_add(1);
                    pending = Some(arrays::element(*array, position));
                } else {
                    out.add(b"]");
                    stack.pop();
                }
            }
            Frame::Object {
                fields,
                next,
                count,
            } => {
                if *next < *count {
                    out.add(b",");
                    let position = *next;
                    *next = next.saturating_add(1);
                    let field = arrays::element(*fields, position);
                    field_into(&mut out, field);
                    pending = Some(objects::field(field, 1));
                } else {
                    out.add(b"}");
                    stack.pop();
                }
            }
        }
    }
    out.done()
}

/// Adds the name of a field and the `:` after it.
fn field_into(out: &mut Written, field: u64) {
    out.add(b"\"");
    escape_into(out, base::bytes(objects::field(field, 0)));
    out.add(b"\":");
}

/// Digits written on the stack, so that a whole number needs no memory of its own.
struct WholeText {
    bytes: [u8; 32],
    length: usize,
}

impl WholeText {
    fn new() -> Self {
        Self {
            bytes: [0; 32],
            length: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        self.bytes.get(..self.length).unwrap_or_default()
    }
}

impl fmt::Write for WholeText {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        let bytes = part.as_bytes();
        let end = self.length.saturating_add(bytes.len());
        if let Some(place) = self.bytes.get_mut(self.length..end) {
            place.copy_from_slice(bytes);
            self.length = end;
            Ok(())
        } else {
            Err(fmt::Error)
        }
    }
}

/// Adds a `Number`: its digits, or one of the texts `"NaN"`, `"Infinity"`, and `"-Infinity"`, for
/// which JSON has no numbers.
fn number_into(out: &mut Written, number: u64) {
    let content = objects::field(number, 0);
    let is_float = matches!(tag(number), WHOLE | BINARY);
    if !is_float {
        out.add(base::bytes(content));
        return;
    }
    let value = f64::from_bits(content);
    if tag(number) == WHOLE {
        let mut text = WholeText::new();
        write!(text, "{value:.0}").ok();
        out.add(text.as_bytes());
    } else if value.is_finite() {
        out.add(
            numbers::float_text(content, NumberType::F64.code())
                .as_str()
                .as_bytes(),
        );
    } else {
        out.add(b"\"");
        out.add(
            numbers::float_text(content, NumberType::F64.code())
                .as_str()
                .as_bytes(),
        );
        out.add(b"\"");
    }
}

/// Adds an array of `u8` as a text in base64.
fn base64_into(out: &mut Written, array: u64) {
    let words = arrays::words(array);
    let length = codes::base64_length(words.len(), Alphabet::Usual);
    out.add(b"\"");
    out.add_with(length, |place| {
        let _ = codes::base64_into(bytes::of_words(words), words.len(), Alphabet::Usual, place);
    });
    out.add(b"\"");
}

/// The variant of an object.
fn tag(object: u64) -> u16 {
    objects::tag_of(object)
}

#[cfg(test)]
mod tests_of_json {
    use asterion_runtime_objects::objects;

    use super::{append_json_escaped, json_escaped, json_text};
    use crate::bytes;
    use crate::text::{new, string};
    use crate::values;

    // [TYP-26]
    #[test]
    fn appending_a_quoted_text_writes_the_escapes_into_the_room() {
        let text = new("a");
        let value = new("b\"c\nd\u{1}");
        let written = append_json_escaped(text, value);
        assert_eq!(string(written), "a\"b\\\"c\\nd\\u0001\"");
        objects::release(written);
        objects::release(value);

        let same = new("x");
        let written = append_json_escaped(same, same);
        assert_eq!(string(written), "x\"x\"");
        objects::release(written);
    }

    // [TYP-26]
    #[test]
    fn a_string_of_json_gets_its_escapes_and_a_plain_one_stays_itself() {
        let plain = new("plain é");
        let same = json_escaped(plain);
        assert_eq!(same, plain);
        let marked = new("a\"b\\c\nd\re\tf\u{1}g\u{1f}");
        let escaped = json_escaped(marked);
        assert_eq!(string(escaped), "a\\\"b\\\\c\\nd\\re\\tf\\u0001g\\u001f");
        for text in [plain, same, marked, escaped] {
            objects::release(text);
        }
        let edge = new("\"\u{1}z");
        let escaped = json_escaped(edge);
        assert_eq!(string(escaped), "\\\"\\u0001z");
        let appended = append_json_escaped(new(""), edge);
        assert_eq!(string(appended), "\"\\\"\\u0001z\"");
        for text in [edge, escaped, appended] {
            objects::release(text);
        }
    }

    /// A `Number` of the variant `tag`, in a `Value`.
    fn number(tag: u16, content: u64, objects: u64) -> u64 {
        values::fields(2, &[values::fields(tag, &[content], objects)], 0b1)
    }

    // [TYP-26]
    #[test]
    fn a_value_is_written_as_json() {
        let whole = |value: f64| number(0, value.to_bits(), 0);
        let binary = |value: f64| number(1, value.to_bits(), 0);
        let items = [
            values::fields(0, &[], 0),
            values::fields(1, &[1], 0),
            values::fields(1, &[0], 0),
            whole(42.0),
            whole(-9_007_199_254_740_991.0),
            binary(1.0),
            binary(1e300),
            binary(f64::NAN),
            binary(f64::NEG_INFINITY),
            number(2, new("19.90"), 0b1),
            values::fields(4, &[bytes::array(b"hello")], 0b1),
            values::fields(5, &[new("2026-12-22")], 0b1),
        ];
        let list = values::fields(6, &[values::object_array(&items)], 0b1);
        let field = values::fields(0, &[new("a\"b"), list], 0b11);
        let text = values::fields(0, &[new("t"), values::fields(3, &[new("x\ny")], 0b1)], 0b11);
        let value = values::fields(7, &[values::object_array(&[field, text])], 0b1);
        let written = json_text(value);
        assert_eq!(
            string(written),
            "{\"a\\\"b\":[null,true,false,42,-9007199254740991,1.0,1e300,\"NaN\",\"-Infinity\",19.90,\
             \"aGVsbG8=\",\"2026-12-22\"],\"t\":\"x\\ny\"}"
        );
        objects::release(written);
        objects::release(value);
    }
}
