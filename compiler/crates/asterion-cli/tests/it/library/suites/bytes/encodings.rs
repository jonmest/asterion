//! Base64 and hexadecimal digits: the examples of RFC 4648, the cases of web-platform-tests, and
//! bytes by chance that a small coder of our own writes as well.

use serde_json::Value;

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::chance::Chance;
use crate::library::suites::program::{self, Target};
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

const WEB: &str = "encodings/web-platform-tests/fetch/data-urls/resources/base64.json";

/// The examples of part 10 of RFC 4648: the first letters of `foobar`, from none to all six.
const EXAMPLES: [[&str; 2]; 7] = [
    ["", ""],
    ["Zg==", "66"],
    ["Zm8=", "666F"],
    ["Zm9v", "666F6F"],
    ["Zm9vYg==", "666F6F62"],
    ["Zm9vYmE=", "666F6F6261"],
    ["Zm9vYmFy", "666F6F626172"],
];

fn suite() -> Suite {
    let mut cases = Vec::new();
    for (count, [base64, hex]) in EXAMPLES.into_iter().enumerate() {
        let bytes: String = "foobar".chars().take(count).collect();
        let name = format!("RFC 4648 `{bytes}`");
        both_ways(&name, bytes.as_bytes(), base64, &mut cases);
        let right = Right::Text(program::hex(bytes.as_bytes()));
        let fields: [&[u8]; 2] = [b"from hex", hex.as_bytes()];
        cases.push(Case::new(
            format!("{name} from capital digits"),
            &fields,
            right,
        ));
    }
    let web: Vec<Value> = serde_json::from_slice(&upstream::bytes(WEB)).unwrap();
    for case in web {
        let (text, bytes): (String, Option<Vec<u8>>) = serde_json::from_value(case).unwrap();
        let right = bytes.map_or(Right::Refused, |bytes| Right::Text(program::hex(&bytes)));
        let name = format!("web {}", Value::String(text.clone()));
        cases.push(Case::new(name, &[b"from base64", text.as_bytes()], right));
    }
    let mut chance = Chance::new(5);
    for index in 0..300 {
        let count = chance.below(40);
        let bytes: Vec<u8> = (0..count).map(|_| chance.next().to_le_bytes()[0]).collect();
        let name = format!("by chance {index}");
        both_ways(&name, &bytes, &base64(&bytes), &mut cases);
    }
    cases.extend(wrong());
    Suite {
        name: "encodings",
        in_pages: true,
        cases,
    }
}

/// Bytes to text and back, in each form.
fn both_ways(name: &str, bytes: &[u8], base64: &str, cases: &mut Vec<Case>) {
    let url: String = base64.replace('+', "-").replace('/', "_");
    let url = url.trim_end_matches('=');
    let hex = program::hex(bytes);
    let digits = if bytes.is_empty() { "" } else { &hex };
    for (form, text) in [
        ("base64", base64),
        ("base64 for URLs", url),
        ("hex", digits),
    ] {
        let to = Right::Text(text.to_owned());
        cases.push(Case::new(
            format!("{name} to {form}"),
            &[form.as_bytes(), bytes],
            to,
        ));
        let from = format!("from {form}");
        let fields = [from.as_bytes(), text.as_bytes()];
        let right = Right::Text(hex.clone());
        cases.push(Case::new(format!("{name} {from}"), &fields, right));
    }
}

/// Texts that are not in the form that is asked for.
fn wrong() -> Vec<Case> {
    let texts = [
        ("from hex", "abc"),
        ("from hex", "0g"),
        ("from hex", "0x12"),
        ("from hex", "12 34"),
        ("from hex", "é"),
        ("from hex", "+1"),
        ("from base64 for URLs", "ab+/"),
        ("from base64 for URLs", "a"),
        ("from base64 for URLs", "YR"),
        ("from base64", "ab-_"),
        ("from base64", "Zg=a"),
        ("from base64", "Zg==Zg=="),
        ("from base64", "Zm9v===="),
        ("from base64", "Zm9v\n"),
        ("from base64", "Zé=="),
    ];
    let cases = texts.map(|(form, text)| {
        let fields = [form.as_bytes(), text.as_bytes()];
        Case::new(format!("wrong {form} {text:?}"), &fields, Right::Refused)
    });
    cases.into()
}

fn base64(bytes: &[u8]) -> String {
    let letters = ('A'..='Z')
        .chain('a'..='z')
        .chain('0'..='9')
        .chain(['+', '/']);
    let letters: Vec<char> = letters.collect();
    let mut text = String::new();
    for part in bytes.chunks(3) {
        let held = part
            .iter()
            .fold(0_usize, |held, byte| held << 8 | usize::from(*byte));
        let held = held << (8 * (3 - part.len()));
        for index in 0..4 {
            let letter = letters[held >> (18 - 6 * index) & 63];
            text.push(if index <= part.len() { letter } else { '=' });
        }
    }
    text
}

#[test]
fn encodings_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn encodings_in_a_page() {
    report::check(&suite(), Target::Browser);
}
