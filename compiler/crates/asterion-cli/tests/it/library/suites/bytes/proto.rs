//! Protocol Buffers: the conformance tests of the project, with bytes and with JSON. The modules for
//! their messages are made by `asterion proto`.

use std::cmp::Ordering;

use serde_json::Value;

use crate::files::folder;
use crate::library::suites::cases::{self, Case, Right};
use crate::library::suites::program::{self, Target};
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

const FOLDER: &str = "proto/protobuf/src/google/protobuf";

fn suite() -> Suite {
    let list = upstream::text("proto/cases.txt");
    let lines = list.lines().filter(|line| !line.starts_with('#'));
    let cases = lines.map(|line| {
        let [name, from, to, message, unknown, content, right] =
            line.split(' ').collect::<Vec<_>>()[..]
        else {
            panic!("{line}");
        };
        let fields = [from, to, message, unknown].map(|field| field.as_bytes().to_vec());
        let right = match (right, to) {
            ("refused", _) => Right::Refused,
            (_, "binary") => {
                let right = right.to_owned();
                Right::Checked(Box::new(move |given| wrong_bytes(given, &right)))
            }
            _ => {
                let right = serde_json::from_slice(&bytes(right)).unwrap();
                Right::Checked(Box::new(move |given| wrong_json(given, &right)))
            }
        };
        Case {
            name: name.to_owned(),
            fields: [fields.as_slice(), &[bytes(content)]].concat(),
            right,
        }
    });
    Suite {
        name: "proto",
        in_pages: true,
        cases: cases.collect(),
    }
}

fn bytes(digits: &str) -> Vec<u8> {
    if digits == "-" {
        return Vec::new();
    }
    let digits = digits.as_bytes().chunks(2);
    let pairs = digits.map(|pair| str::from_utf8(pair).unwrap());
    pairs
        .map(|pair| u8::from_str_radix(pair, 16).unwrap())
        .collect()
}

/// Both programs write the fields in the order of their numbers, and unknown ones after them. Only
/// the order of the entries of a map is open.
fn wrong_bytes(given: &str, right: &str) -> Option<String> {
    let in_order = |digits: &str| {
        let mut fields = fields(&bytes(digits));
        // Each entry of a map is a field, and those of the messages have these numbers.
        fields.sort_by(|a, b| match (a.0, b.0) {
            (56..=74, 56..=74) => a.cmp(b),
            _ => Ordering::Equal,
        });
        fields
    };
    let is_same = given == right || in_order(given) == in_order(right);
    (!is_same).then(|| cases::different(given, right)).flatten()
}

/// The fields of a message with their numbers. Bytes that are no field are one with the number 0.
fn fields(bytes: &[u8]) -> Vec<(u64, Vec<u8>)> {
    let mut fields = Vec::new();
    let mut rest = bytes;
    while !rest.is_empty() {
        let field = field(rest).filter(|(_, length)| *length <= rest.len());
        let (number, length) = field.unwrap_or((0, rest.len()));
        let (field, after) = rest.split_at(length);
        fields.push((number, field.to_vec()));
        rest = after;
    }
    fields
}

/// The number of the first field and how many bytes it has.
fn field(bytes: &[u8]) -> Option<(u64, usize)> {
    let (tag, head) = number(bytes)?;
    let (value, size) = number(bytes.get(head..)?).unwrap_or((0, 0));
    let length = match tag % 8 {
        0 => size,
        1 => 8,
        2 => size + usize::try_from(value).ok()?,
        5 => 4,
        _ => return None,
    };
    Some((tag / 8, head + length))
}

/// A number with seven bits in each byte, and how many bytes it has.
fn number(bytes: &[u8]) -> Option<(u64, usize)> {
    let size = bytes.iter().take(10).position(|byte| *byte < 128)? + 1;
    let digits = bytes.iter().take(size).rev();
    let value = digits.fold(0_u64, |value, byte| value << 7 | u64::from(byte & 127));
    Some((value, size))
}

fn wrong_json(given: &str, right: &Value) -> Option<String> {
    let given: Value = match serde_json::from_str(given) {
        Ok(given) => given,
        Err(problem) => return Some(format!("writes {}: {problem}", cases::short(given))),
    };
    (!same(&given, right)).then(|| format!("gives {given}, not {right}"))
}

/// Whether two values are the same. A number of 32 bits can be written with fewer digits.
fn same(given: &Value, right: &Value) -> bool {
    match (given, right) {
        (Value::Number(given), Value::Number(right)) => {
            let (given, right) = (given.as_f64().unwrap(), right.as_f64().unwrap());
            (given - right).abs() <= right.abs() * 1e-7
        }
        (Value::Array(given), Value::Array(right)) => {
            given.len() == right.len() && given.iter().zip(right).all(|(a, b)| same(a, b))
        }
        (Value::Object(given), Value::Object(right)) => {
            let mut pairs = given.iter().zip(right);
            given.len() == right.len() && pairs.all(|(a, b)| a.0 == b.0 && same(a.1, b.1))
        }
        (given, right) => given == right,
    }
}

fn run(target: Target) {
    let place = program::write("proto", "proto", target);
    let folder = place.join("proto/google/protobuf");
    folder::create(&folder);
    for file in upstream::files(FOLDER) {
        let content = upstream::text(&format!("{FOLDER}/{file}"));
        folder::write(&folder.join(file), &content);
    }
    program::make_messages(&place);
    let program = program::compile(&place, target);
    let suite = suite();
    let answers = program::answers(&program, target, &suite.cases, |_| false);
    report::compare(&suite, target, &answers, &program);
}

// [PRG-74], [PRG-235]
#[test]
fn messages_as_machine_code() {
    run(Target::Native);
}

// [PRG-74], [PRG-235]
#[test]
fn messages_as_javascript() {
    run(Target::Browser);
}
