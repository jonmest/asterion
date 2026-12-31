//! JSON as text (TYP-26): the escapes of a string of JSON, and a whole `Value` of `std/encoding`
//! written into one buffer.

use asterion_abi::{NumberType, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};

use super::base;
use crate::arrays;
use crate::bytes;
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
    byte == b'"' || byte == b'\\' || byte < 32
}

/// The text with the escapes that a string of JSON needs: `\"`, `\\`, `\n`, `\r`, `\t`, and `\u00`
/// with two small hex digits for each other character before the space. A text that needs none is
/// given back itself, so that writing JSON copies it only once.
#[must_use]
pub fn json_escaped(text: u64) -> u64 {
    let bytes = base::bytes(text);
    if !bytes.iter().any(|byte| needs_escape(*byte)) {
        objects::retain(text);
        return text;
    }
    let mut escaped = Vec::with_capacity(bytes.len() + 8);
    escape_into(&mut escaped, bytes);
    base::from_bytes(&escaped)
}

/// Adds `bytes`, which are UTF-8, with the escapes of a string of JSON.
fn escape_into(out: &mut Vec<u8>, bytes: &[u8]) {
    escape_json(bytes, |part| out.extend_from_slice(part));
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

/// What is left to write.
enum Step {
    Value(u64),
    /// A field of an object: a tuple of its name and its value.
    Field(u64),
    Bytes(&'static [u8]),
}

/// `json_text(value)`: the value as text without spaces, written into one buffer: the fields of an
/// object in their order, a number with the digits that it has, and bytes in base64. Lists and objects inside each other are written without recursion, however deep they are.
#[must_use]
pub fn json_text(json: u64) -> u64 {
    let mut out = Vec::with_capacity(64);
    let mut steps = vec![Step::Value(json)];
    while let Some(step) = steps.pop() {
        match step {
            Step::Bytes(bytes) => out.extend_from_slice(bytes),
            Step::Field(field) => {
                out.push(b'"');
                escape_into(&mut out, base::bytes(objects::field(field, 0)));
                out.extend_from_slice(b"\":");
                steps.push(Step::Value(objects::field(field, 1)));
            }
            Step::Value(value) => match tag(value) {
                NULL => out.extend_from_slice(b"null"),
                BOOLEAN if objects::field(value, 0) != 0 => out.extend_from_slice(b"true"),
                BOOLEAN => out.extend_from_slice(b"false"),
                NUMBER => number_into(&mut out, objects::field(value, 0)),
                BYTES => base64_into(&mut out, objects::field(value, 0)),
                TEXT | MOMENT => {
                    out.push(b'"');
                    escape_into(&mut out, base::bytes(objects::field(value, 0)));
                    out.push(b'"');
                }
                LIST => {
                    let items = objects::field(value, 0);
                    inside(&mut out, &mut steps, items, LIST_MARKS, Step::Value);
                }
                OBJECT => {
                    let fields = objects::field(value, 0);
                    inside(&mut out, &mut steps, fields, OBJECT_MARKS, Step::Field);
                }
                _ => {}
            },
        }
    }
    base::from_bytes(&out)
}

/// What opens and what closes a list or an object.
#[derive(Clone, Copy)]
struct Marks {
    open: u8,
    close: &'static [u8],
}

const LIST_MARKS: Marks = Marks {
    open: b'[',
    close: b"]",
};

const OBJECT_MARKS: Marks = Marks {
    open: b'{',
    close: b"}",
};

/// Opens a list or an object of the elements of `array`, and notes its elements, with `,` between
/// them, and its end as what comes next.
fn inside(
    out: &mut Vec<u8>,
    steps: &mut Vec<Step>,
    array: u64,
    marks: Marks,
    step: fn(u64) -> Step,
) {
    out.push(marks.open);
    steps.push(Step::Bytes(marks.close));
    for position in (0..arrays::length(array)).rev() {
        steps.push(step(arrays::element(array, position)));
        if position > 0 {
            steps.push(Step::Bytes(b","));
        }
    }
}

/// Adds a `Number`: its digits, or one of the texts `"NaN"`, `"Infinity"`, and `"-Infinity"`, for
/// which JSON has no numbers.
fn number_into(out: &mut Vec<u8>, number: u64) {
    let content = objects::field(number, 0);
    let is_float = matches!(tag(number), WHOLE | BINARY);
    if !is_float {
        out.extend_from_slice(base::bytes(content));
        return;
    }
    let value = f64::from_bits(content);
    if tag(number) == WHOLE {
        out.extend_from_slice(format!("{value:.0}").as_bytes());
    } else if value.is_finite() {
        out.extend_from_slice(
            numbers::float_text(content, NumberType::F64.code())
                .as_str()
                .as_bytes(),
        );
    } else {
        out.push(b'"');
        out.extend_from_slice(
            numbers::float_text(content, NumberType::F64.code())
                .as_str()
                .as_bytes(),
        );
        out.push(b'"');
    }
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Adds an array of `u8` as a text in base64 (RFC 4648).
fn base64_into(out: &mut Vec<u8>, array: u64) {
    let bytes = bytes::to_vec(array);
    out.push(b'"');
    for part in bytes.chunks(3) {
        let at = |position: usize| part.get(position).copied().map_or(0, u32::from);
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for (position, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            let letter = usize::try_from(bits >> shift & 63).unwrap_or(0);
            let letter = LETTERS.get(letter).filter(|_| position <= part.len());
            out.push(letter.copied().unwrap_or(b'='));
        }
    }
    out.push(b'"');
}

/// The variant of an object.
fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(u16::MAX, |shape| shape.tag)
}

#[cfg(test)]
mod tests_of_json {
    use asterion_runtime_objects::objects;

    use super::{json_escaped, json_text};
    use crate::bytes;
    use crate::text::{new, string};
    use crate::values;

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
