//! JSON: `JSONTestSuite`. The value of a case that has to be taken is the one that `serde_json`
//! reads. It also reads what the library writes: those values, and some by chance.

use serde_json::{Value, json};

use crate::library::suites::cases::{self, Case, Right};
use crate::library::suites::chance::Chance;
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::{upstream, values};

const FOLDER: &str = "json/JSONTestSuite/test_parsing";

fn suite() -> Suite {
    let names = upstream::files(FOLDER).into_iter();
    let mut cases = Vec::new();
    for name in names {
        let content = upstream::bytes(&format!("{FOLDER}/{name}"));
        let right = match name.split_once('_') {
            Some(("y", _)) => {
                let value: Value = serde_json::from_slice(&content).unwrap();
                cases.push(written(&name, value.clone()));
                Right::Json(value)
            }
            Some(("n", _)) => Right::Refused,
            _ => Right::Either,
        };
        cases.push(Case::new(name, &[b"read", &content], right));
    }
    let mut chance = Chance::new(3);
    for index in 0..500 {
        let value = value(&mut chance, 4);
        let text = value.to_string();
        cases.push(written(&format!("by chance {index}"), value.clone()));
        cases.push(Case::new(
            format!("by chance {index}"),
            &[b"read", text.as_bytes()],
            Right::Json(value),
        ));
    }
    cases.extend(typed());
    Suite {
        name: "json",
        in_pages: true,
        cases,
    }
}

/// `serde_json` has to read the same from what the library writes, and a whole number without a
/// point: many programs refuse `8080.0` where they expect one.
fn written(name: &str, value: Value) -> Case {
    let words = values::words(&value);
    let check = move |text: &str| match serde_json::from_str::<Value>(text) {
        Ok(given) if is_same(&given, &value) => None,
        Ok(_) => cases::different(text, &value.to_string()),
        Err(problem) => Some(format!(
            "writes {}, which is no JSON: {problem}",
            cases::short(text)
        )),
    };
    let right = Right::Checked(Box::new(check));
    Case::new(
        format!("{name} written"),
        &[b"write", words.as_bytes()],
        right,
    )
}

fn is_same(given: &Value, right: &Value) -> bool {
    match (given, right) {
        (Value::Number(given), Value::Number(right)) if right.is_f64() => {
            // `serde_json` reads some numbers as one that is next to them.
            let near = |bits: u64| bits.abs_diff(right.as_f64().unwrap().to_bits()) <= 1;
            near(given.as_f64().unwrap().to_bits())
        }
        (Value::Array(given), Value::Array(right)) => {
            given.len() == right.len() && given.iter().zip(right).all(|(a, b)| is_same(a, b))
        }
        (Value::Object(given), Value::Object(right)) => {
            let mut pairs = given.iter().zip(right);
            given.len() == right.len() && pairs.all(|(a, b)| a.0 == b.0 && is_same(a.1, b.1))
        }
        (given, right) => given == right,
    }
}

/// A value by chance.
fn value(chance: &mut Chance, depth: usize) -> Value {
    const CHARACTERS: [char; 16] = [
        'a', 'Z', ' ', '"', '\\', '/', '\n', '\r', '\t', '\u{0}', '\u{1f}', '\u{7f}', 'é',
        '\u{2028}', '\u{ffff}', '😀',
    ];
    let text = |chance: &mut Chance| -> String {
        let count = chance.below(6);
        (0..count).map(|_| CHARACTERS[chance.below(16)]).collect()
    };
    match chance.below(if depth == 0 { 5 } else { 7 }) {
        0 => Value::Null,
        1 => json!(chance.below(2) == 0),
        2 => json!(text(chance)),
        3 => {
            let bits = 1 + chance.below(53);
            let number = i64::try_from(chance.next() >> (64 - bits)).unwrap();
            json!(if chance.below(2) == 0 {
                number
            } else {
                -number
            })
        }
        4 => {
            let number = f64::from_bits(chance.next());
            let few = f64::from(u32::try_from(chance.below(100_000)).unwrap()) / 1000.0 + 0.5e-4;
            json!(if number.is_finite() && chance.below(2) == 0 {
                number
            } else {
                few
            })
        }
        5 => {
            let count = chance.below(4);
            (0..count).map(|_| value(chance, depth - 1)).collect()
        }
        _ => {
            let count = chance.below(4);
            let fields = (0..count).map(|_| (text(chance), value(chance, depth - 1)));
            Value::Object(fields.collect())
        }
    }
}

/// Numbers that are read into a type. Each has to be exact, or refused.
fn typed() -> Vec<Case> {
    let numbers = [
        ("i64", "9007199254740993", Some("9007199254740993")),
        ("i64", "-9223372036854775808", Some("-9223372036854775808")),
        ("i64", "9223372036854775807", Some("9223372036854775807")),
        ("i64", "9223372036854775808", None),
        ("i64", "1.5", None),
        ("u64", "18446744073709551615", Some("18446744073709551615")),
        ("u64", "18446744073709551616", None),
        ("u64", "-1", None),
        ("usize", "9007199254740991", Some("9007199254740991")),
        ("i32", "2147483647", Some("2147483647")),
        ("i32", "2147483648", None),
        ("i32", "1e2", Some("100")),
        ("i32", "1.0", Some("1")),
        ("i32", "\"1\"", None),
        ("u8", "256", None),
        ("u8", "-1", None),
        ("Decimal", "19.99", Some("19.99")),
        ("Decimal", "0.1", Some("0.1")),
        (
            "Decimal",
            "12345678901234567890.123456789",
            Some("12345678901234567890.123456789"),
        ),
        ("Decimal", "1e3", Some("1000")),
        ("f64", "0.1", Some("0.1")),
        ("f64", "5e-324", Some("5e-324")),
    ];
    let cases = numbers.into_iter().map(|(kind, text, right)| {
        let right = right.map_or(Right::Refused, |right| Right::Text(right.to_owned()));
        let name = format!("{kind} from {text}");
        Case::new(name, &[kind.as_bytes(), text.as_bytes()], right)
    });
    cases.collect()
}

#[test]
fn json_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn json_in_a_page() {
    report::check(&suite(), Target::Browser);
}
