//! JSON as text (TYP-26): the escapes of a string of JSON, and a whole value of `Json` of
//! `std/json` written into one buffer.

use asterion_abi::{NumberType, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};

use super::base;
use crate::arrays;
use crate::numbers;

/// The tags of the variants of `Json`, in the order of their declaration in `std/json`.
const NULL: u16 = 0;
const BOOLEAN: u16 = 1;
const NUMBER: u16 = 2;
const TEXT: u16 = 3;
const LIST: u16 = 4;
const OBJECT: u16 = 5;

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
    let mut rest = bytes;
    while let Some(next) = rest.iter().position(|byte| needs_escape(*byte)) {
        let (plain, marked) = rest.split_at(next);
        out.extend_from_slice(plain);
        let Some((&byte, after)) = marked.split_first() else {
            return;
        };
        match byte {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            _ => out.extend_from_slice(&[b'\\', b'u', b'0', b'0', hex(byte / 16), hex(byte % 16)]),
        }
        rest = after;
    }
    out.extend_from_slice(rest);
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

/// `json_text(json)`: the value as text without spaces, written into one buffer, as `to_text` of
/// `std/json` says: the fields of an object in their order, and a number as `number_text` writes
/// it. Lists and objects inside each other are written without recursion, however deep they are.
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
                NUMBER => number_into(&mut out, f64::from_bits(objects::field(value, 0))),
                TEXT => {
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

/// Adds a number as JSON has it: `null` for one that JSON does not have, `-0`, a whole number
/// below 10^15 without `.`, and another one as its text in the language.
fn number_into(out: &mut Vec<u8>, number: f64) {
    if !number.is_finite() {
        out.extend_from_slice(b"null");
    } else if number == 0.0 && number.is_sign_negative() {
        out.extend_from_slice(b"-0");
    } else if number.trunc().to_bits() == number.to_bits() && number.abs() < 1e15 {
        out.extend_from_slice(format!("{number:.0}").as_bytes());
    } else {
        out.extend_from_slice(
            numbers::float_text(number.to_bits(), NumberType::F64.code()).as_bytes(),
        );
    }
}

/// The variant of an object.
fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(u16::MAX, |shape| shape.tag)
}

#[cfg(test)]
mod tests_of_json {
    use asterion_runtime_objects::objects;

    use super::{json_escaped, json_text};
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

    // [TYP-26]
    #[test]
    fn a_value_of_json_is_written_as_to_text_writes_it() {
        let number = |value: f64| values::fields(2, &[value.to_bits()], 0);
        let items = [
            values::fields(0, &[], 0),
            values::fields(1, &[1], 0),
            values::fields(1, &[0], 0),
            number(42.0),
            number(-0.0),
            number(0.5),
            number(1e15),
            number(f64::NAN),
        ];
        let list = values::fields(4, &[values::object_array(&items)], 0b1);
        let field = values::fields(0, &[new("a\"b"), list], 0b11);
        let text = values::fields(0, &[new("t"), values::fields(3, &[new("x\ny")], 0b1)], 0b11);
        let json = values::fields(5, &[values::object_array(&[field, text])], 0b1);
        let written = json_text(json);
        assert_eq!(
            string(written),
            "{\"a\\\"b\":[null,true,false,42,-0,0.5,1000000000000000.0,null],\"t\":\"x\\ny\"}"
        );
        objects::release(written);
        objects::release(json);
    }
}
