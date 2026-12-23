//! Numbers from text and to text: `parse-number-fxx-test-data`, and numbers by chance that are
//! compared with what the standard library of Rust makes of them.

use std::collections::BTreeSet;
use std::fmt::LowerExp;
use std::str::FromStr;

use crate::library::suites::cases::{self, Case, Right};
use crate::library::suites::chance::Chance;
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

const FOLDERS: [&str; 2] = [
    "numbers/parse-number-fxx-test-data/data",
    "numbers/every-1000th-line",
];

fn suite() -> Suite {
    let mut cases = from_text();
    cases.extend(to_text());
    cases.extend(whole());
    Suite {
        name: "numbers",
        in_pages: true,
        cases,
    }
}

/// Each line of the suite has the bits of the number as an `f16`, an `f32`, and an `f64`, and the
/// text. A text that is in several files is taken once.
fn from_text() -> Vec<Case> {
    let mut seen = BTreeSet::new();
    let mut cases = Vec::new();
    for folder in FOLDERS {
        for file in upstream::files(folder) {
            let Some(name) = file.strip_suffix(".txt") else {
                continue;
            };
            let lines = upstream::text(&format!("{folder}/{file}"));
            for (index, line) in lines.lines().enumerate() {
                let [_, narrow, wide, text] = line.split(' ').collect::<Vec<_>>()[..] else {
                    panic!("{file}: {line}");
                };
                if !seen.insert(text.to_owned()) {
                    continue;
                }
                let place = format!("{name}:{} {}", index + 1, cases::short(text));
                let narrow = u32::from_str_radix(narrow, 16).unwrap();
                let wide = u64::from_str_radix(wide, 16).unwrap();
                let input = text.as_bytes();
                cases.push(Case::new(
                    format!("f32 {place}"),
                    &[b"f32", input],
                    float(
                        format!("{narrow:x}"),
                        f32::from_bits(narrow),
                        f32::is_finite,
                    ),
                ));
                cases.push(Case::new(
                    format!("f64 {place}"),
                    &[b"f64", input],
                    float(format!("{wide:x}"), f64::from_bits(wide), f64::is_finite),
                ));
            }
        }
    }
    cases
}

/// The answer has the bits and the shortest text. A number that is too large has to be refused, as
/// the library promises.
fn float<T>(bits: String, number: T, is_finite: fn(T) -> bool) -> Right
where
    T: Copy + LowerExp + FromStr + PartialEq + Send + 'static,
{
    if !is_finite(number) {
        return Right::Refused;
    }
    Right::Checked(Box::new(move |answer| {
        let (given, text) = answer.split_once(' ').unwrap();
        if given != bits {
            return Some(format!("has the bits {given}, not {bits}"));
        }
        wrong_text(text, number)
    }))
}

/// What is wrong with the text of a number: it is the number, and has as few digits as Rust needs.
/// Between two such texts that are equally near, Rust and JavaScript choose differently.
fn wrong_text<T>(text: &str, number: T) -> Option<String>
where
    T: Copy + LowerExp + FromStr + PartialEq,
{
    let right = format!("{number:e}");
    let length = |text: &str| digits(text).0.trim_start_matches('-').len();
    let is_right = text.starts_with('-') == right.starts_with('-')
        && length(text) == length(&right)
        && text.parse().is_ok_and(|given: T| given == number);
    (!is_right).then(|| format!("is written {}, not {right}", cases::short(text)))
}

/// The digits of a number without zeros around them, with its sign, and the power of ten that the
/// digits as a whole number are multiplied with.
fn digits(text: &str) -> (String, i64) {
    let (number, power) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let (whole, places) = number.split_once('.').unwrap_or((number, ""));
    let power = power
        .trim_start_matches('+')
        .parse::<i64>()
        .unwrap_or(i64::MAX);
    let sign = if whole.starts_with('-') { "-" } else { "" };
    let all = format!("{}{places}", whole.trim_start_matches('-'));
    let short = all.trim_end_matches('0');
    if short.is_empty() {
        return (format!("{sign}0"), 0);
    }
    let zeros = i64::try_from(all.len() - short.len()).unwrap();
    let places = i64::try_from(places.len()).unwrap();
    let digits = format!("{sign}{}", short.trim_start_matches('0'));
    (digits, power.saturating_add(zeros - places))
}

/// Numbers by chance: any bits, and numbers with few digits.
fn to_text() -> Vec<Case> {
    let mut chance = Chance::new(1);
    let mut cases = Vec::new();
    for index in 0..4000 {
        let bits = chance.next();
        let wide = if index % 2 == 0 {
            f64::from_bits(bits)
        } else {
            let power = chance.below(40);
            format!("{}e-{power}", bits % 100_000).parse().unwrap()
        };
        let narrow = f32::from_bits(u32::try_from(bits >> 32).unwrap());
        if wide.is_finite() {
            let bits = format!("{:x}", wide.to_bits());
            let right = Right::Checked(Box::new(move |text| wrong_text(text, wide)));
            let name = format!("print f64 {index} {bits}");
            cases.push(Case::new(name, &[b"print f64", bits.as_bytes()], right));
        }
        if narrow.is_finite() {
            let bits = format!("{:x}", narrow.to_bits());
            let right = Right::Checked(Box::new(move |text| wrong_text(text, narrow)));
            let name = format!("print f32 {index} {bits}");
            cases.push(Case::new(name, &[b"print f32", bits.as_bytes()], right));
        }
    }
    cases
}

/// Whole numbers around the ends of each type, and texts that are none.
fn whole() -> Vec<Case> {
    let mut cases = Vec::new();
    add_whole::<i8>("i8", &mut cases);
    add_whole::<i16>("i16", &mut cases);
    add_whole::<i32>("i32", &mut cases);
    add_whole::<i64>("i64", &mut cases);
    add_whole::<u8>("u8", &mut cases);
    add_whole::<u16>("u16", &mut cases);
    add_whole::<u32>("u32", &mut cases);
    add_whole::<u64>("u64", &mut cases);
    add_whole::<u64>("usize", &mut cases);
    cases
}

fn add_whole<T: FromStr + ToString>(kind: &str, cases: &mut Vec<Case>) {
    let mut texts: Vec<String> = [
        "",
        "-",
        "--1",
        "0",
        "-0",
        "00",
        "007",
        "-007",
        " 1",
        "1 ",
        "1.0",
        "1e3",
        "0x10",
        "1_000",
        "1,000",
        "\u{0661}",
        "\u{ff11}",
        "\u{2212}1",
        "1\0",
        "abc",
    ]
    .map(str::to_owned)
    .to_vec();
    for bits in [7, 8, 15, 16, 31, 32, 53, 63, 64, 65] {
        for step in -2..=2 {
            let number = (1_i128 << bits) + step;
            texts.extend([number.to_string(), (-number).to_string()]);
        }
    }
    texts.push("9".repeat(400));
    texts.push(format!("{}1", "0".repeat(400)));
    for text in texts {
        let right = match text.parse::<T>() {
            Ok(number) => Right::Text(number.to_string()),
            // Rust refuses this for a type without a sign, and others do not.
            Err(_) if text == "-0" => Right::Either,
            Err(_) => Right::Refused,
        };
        let name = format!("{kind} {:?}", cases::short(&text));
        cases.push(Case::new(name, &[kind.as_bytes(), text.as_bytes()], right));
    }
}

#[test]
fn numbers_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn numbers_in_a_page() {
    report::check(&suite(), Target::Browser);
}

#[test]
fn the_digits_of_a_number_do_not_depend_on_how_it_is_written() {
    assert_eq!(digits("1200"), digits("1.2e3"));
    assert_eq!(digits("0.0012"), digits("1.2e-3"));
    assert_eq!(digits("-0.0"), digits("-0e0"));
    assert_ne!(digits("0.1"), digits("0.10000000000000001"));
}
