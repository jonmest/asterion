//! Large and small letters, and what is a letter, by the files of Unicode 17.0. A page asks the
//! browser, whose version of Unicode has to be the same for this: that of Node 26 is.

use std::collections::BTreeMap;

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

const FOLDER: &str = "unicode/ucd";

/// The large and the small form of each character that has another one.
type Forms = BTreeMap<u32, [String; 2]>;

fn suite() -> Suite {
    let forms = forms();
    let mut cases = Vec::new();
    for (code, [upper, lower]) in &forms {
        let one = char::from_u32(*code).unwrap().to_string();
        for (operation, right) in [("upper", upper), ("lower", lower)] {
            let single = if right.chars().count() == 1 {
                right
            } else {
                &one
            };
            for (operation, right) in [
                (operation.to_owned(), right),
                (format!("char {operation}"), single),
            ] {
                let fields = [operation.as_bytes(), one.as_bytes()];
                let name = format!("{operation} U+{code:04X}");
                cases.push(Case::new(name, &fields, Right::Text(right.clone())));
            }
        }
    }
    let with_case: Vec<u32> = forms.keys().copied().collect();
    let letters = letters();
    for (what, codes) in [("with case", with_case), ("letters", letters)] {
        for start in (0..0x11_0000).step_by(0x1000) {
            let end = start + 0xfff;
            let in_block = codes
                .iter()
                .copied()
                .filter(|code| (start..=end).contains(code));
            let right = Right::Text(ranges(in_block));
            let range = format!("{start} {end}");
            let name = format!("{what} from U+{start:04X}");
            cases.push(Case::new(name, &[what.as_bytes(), range.as_bytes()], right));
        }
    }
    cases.extend(words());
    Suite {
        name: "unicode",
        in_pages: true,
        cases,
    }
}

fn code(text: &str) -> u32 {
    u32::from_str_radix(text.trim(), 16).unwrap()
}

fn text(codes: &str) -> String {
    let codes = codes.split_whitespace().map(code);
    codes.map(|code| char::from_u32(code).unwrap()).collect()
}

/// The simple forms, and those of `SpecialCasing.txt` that do not depend on what is around.
fn forms() -> Forms {
    let mut forms = Forms::new();
    let data = upstream::text(&format!("{FOLDER}/UnicodeData-with-case.txt"));
    for line in data.lines() {
        let fields: Vec<&str> = line.split(';').collect();
        let form = |at: usize| {
            let other = Some(fields[at]).filter(|field| !field.is_empty());
            text(other.unwrap_or(fields[0]))
        };
        forms.insert(code(fields[0]), [form(12), form(13)]);
    }
    let special = upstream::text(&format!("{FOLDER}/SpecialCasing.txt"));
    for line in special.lines() {
        let line = line.split('#').next().unwrap_or_default();
        let fields: Vec<&str> = line.split(';').map(str::trim).collect();
        // A line with a condition has a field more.
        if let [one, lower, _, upper, ""] = fields[..] {
            forms.insert(code(one), [text(upper), text(lower)]);
        }
    }
    let is_other = |code: u32, forms: &[String; 2]| {
        let one = char::from_u32(code).unwrap().to_string();
        forms.iter().any(|form| *form != one)
    };
    forms.retain(|code, forms| is_other(*code, forms));
    forms
}

fn letters() -> Vec<u32> {
    let data = upstream::text(&format!("{FOLDER}/DerivedCoreProperties-Alphabetic.txt"));
    let ranges = data.lines().map(|line| {
        let range = line.split(';').next().unwrap().trim();
        let (start, end) = range.split_once("..").unwrap_or((range, range));
        code(start)..=code(end)
    });
    ranges.flatten().collect()
}

/// Codes in their order as ranges, such as `65-90 97-122`.
fn ranges(codes: impl Iterator<Item = u32>) -> String {
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for code in codes {
        match ranges.last_mut() {
            Some((_, end)) if *end + 1 == code => *end = code,
            _ => ranges.push((code, code)),
        }
    }
    let texts = ranges.iter().map(|(start, end)| format!("{start}-{end}"));
    texts.collect::<Vec<_>>().join(" ")
}

/// Words in which a letter depends on what is around it: the last sigma of a word is another one.
fn words() -> Vec<Case> {
    let words = [
        ("lower", "ΟΔΥΣΣΕΥΣ", "οδυσσευς"),
        ("lower", "ΣΑΣ ΣΑΣ.", "σας σας."),
        ("lower", "Σ", "σ"),
        ("lower", "Α\u{301}Σ", "α\u{301}ς"),
        ("lower", "ΑΣ\u{301}Α", "ασ\u{301}α"),
        ("lower", "İI", "i\u{307}i"),
        ("upper", "straße", "STRASSE"),
        ("upper", "ŉ ﬁ", "ʼN FI"),
        ("upper", "ıi", "II"),
    ];
    let cases = words.map(|(operation, word, right)| {
        let fields = [operation.as_bytes(), word.as_bytes()];
        Case::new(
            format!("{operation} {word}"),
            &fields,
            Right::Text(right.to_owned()),
        )
    });
    cases.into()
}

#[test]
fn letters_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn letters_in_a_page() {
    report::check(&suite(), Target::Browser);
}
