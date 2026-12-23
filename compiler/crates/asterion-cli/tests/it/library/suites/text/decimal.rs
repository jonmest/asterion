//! Exact numbers with a point: what `decimal` of Python makes of numbers by chance. The tests of
//! Mike Cowlishaw, which check that one, have no license that would allow a copy.

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

/// Texts, and how the library writes the number, if it is one.
const TEXTS: [(&str, Option<&str>); 32] = [
    ("0", Some("0")),
    ("-0", Some("0")),
    ("-0.000", Some("0")),
    ("007", Some("7")),
    ("1.50", Some("1.5")),
    ("-12.34", Some("-12.34")),
    ("100", Some("100")),
    (
        "0.000000000000000000000000000001",
        Some("0.000000000000000000000000000001"),
    ),
    (
        "123456789012345678901234567890",
        Some("123456789012345678901234567890"),
    ),
    ("", None),
    ("-", None),
    (".", None),
    (".5", None),
    ("5.", None),
    ("+1", None),
    ("--1", None),
    ("1-", None),
    ("1.2.3", None),
    ("1..2", None),
    (" 1", None),
    ("1 ", None),
    ("1\n", None),
    ("1,5", None),
    ("1,000", None),
    ("1_000", None),
    ("1e3", None),
    ("0x10", None),
    ("NaN", None),
    ("Infinity", None),
    ("\u{ff11}", None),
    ("\u{661}", None),
    ("\u{2212}1", None),
];

fn suite() -> Suite {
    let texts = TEXTS.into_iter().map(|(text, right)| {
        let right = right.map_or(Right::Refused, |right| Right::Text(right.to_owned()));
        Case::new(
            format!("parse {text:?}"),
            &[b"parse", text.as_bytes()],
            right,
        )
    });
    let results = upstream::text("decimal/python.txt");
    let lines = results.lines().filter(|line| !line.starts_with('#'));
    let results = lines.enumerate().map(|(index, line)| {
        let words: Vec<&str> = line.split(' ').collect();
        let [asked @ .., right] = &words[..] else {
            panic!("{line}");
        };
        Case {
            name: format!("{index} {}", asked.join(" ")),
            fields: asked.iter().map(|word| word.as_bytes().to_vec()).collect(),
            right: Right::Text((*right).to_owned()),
        }
    });
    Suite {
        name: "decimal",
        in_pages: true,
        cases: texts.chain(results).collect(),
    }
}

#[test]
fn decimals_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn decimals_in_a_page() {
    report::check(&suite(), Target::Browser);
}
