//! Regular expressions: the cases of the Rust crate `regex`, which is behind the library. So this is
//! about our own layer: positions count characters and not bytes, and groups, `replace`, and `split`
//! follow from the matches.

use serde_json::{Value, json};
use toml::Table;

use crate::library::suites::cases::{self, Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

const FOLDER: &str = "regex/regex-1.13.2/testdata";

/// Settings that the library does not have. A case with one of them is left out.
const SETTINGS: [&str; 6] = [
    "anchored",
    "bounds",
    "line-terminator",
    "match-kind",
    "match-limit",
    "search-kind",
];

fn suite(target: Target) -> Suite {
    let mut cases = Vec::new();
    for file in upstream::files(FOLDER) {
        let tests: Table = upstream::text(&format!("{FOLDER}/{file}")).parse().unwrap();
        let tests = tests.get("test").and_then(toml::Value::as_array).unwrap();
        for (index, test) in tests.iter().enumerate() {
            let place = format!("{file}:{}", index + 1);
            cases.extend(case(&place, test.as_table().unwrap(), target));
        }
    }
    Suite {
        name: "regex",
        in_pages: true,
        cases,
    }
}

/// The case, unless it is about something that the library does not have: a setting, several
/// patterns at once, or bytes that are no text.
fn case(place: &str, test: &Table, target: Target) -> Option<Case> {
    let is = |name: &str, other: bool| test.get(name) == Some(&toml::Value::Boolean(other));
    let has_setting = SETTINGS.iter().any(|setting| test.contains_key(*setting));
    let pattern = test.get("regex")?.as_str()?;
    let haystack = test.get("haystack")?.as_str()?;
    let haystack = if is("unescape", true) {
        unescaped(haystack)?
    } else {
        haystack.to_owned()
    };
    if has_setting || is("utf8", false) {
        return None;
    }
    let flags = match (is("case-insensitive", true), is("unicode", false)) {
        (true, false) => "(?i)",
        (true, true) => "(?i-u)",
        (false, true) if !haystack.is_ascii() => return None,
        (false, true) => "(?-u)",
        (false, false) => "",
    };
    let pattern = format!("{flags}{pattern}");
    let label = format!("{place} {}", test.get("name")?.as_str()?);
    let matches = test.get("matches").and_then(toml::Value::as_array);
    let first = matches.and_then(|matches| matches.first()?.as_array());
    // A match without groups is a pair of numbers.
    let groups = first.map_or(0, |parts| {
        let has_groups = parts.first().is_some_and(toml::Value::is_array);
        if has_groups { parts.len() } else { 1 }
    });
    let count = groups.to_string();
    let fields = [pattern.as_bytes(), haystack.as_bytes(), count.as_bytes()];
    if is("compiles", false) {
        // A page says of such a pattern that it needs the native target.
        let right = match target {
            Target::Native => Right::Refused,
            Target::Browser => Right::Either,
        };
        return Some(Case::new(label, &fields, right));
    }
    let right = about(&haystack, test.get("matches")?.as_array()?);
    let check = move |answer: &str| {
        let given: Value = serde_json::from_str(answer).unwrap();
        // A page has only a part of the syntax.
        let is_not_here = target == Target::Browser && given == json!("not here");
        if is_not_here {
            None
        } else {
            cases::difference(&given, &right, "")
        }
    };
    let right = Right::Checked(Box::new(check));
    Some(Case::new(label, &fields, right))
}

/// The text without escapes such as `\xE2`, if it is UTF-8.
fn unescaped(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut characters = text.chars();
    while let Some(first) = characters.next() {
        if first != '\\' {
            bytes.extend(first.to_string().bytes());
            continue;
        }
        bytes.push(match characters.next()? {
            'n' => b'\n',
            'r' => b'\r',
            't' => b'\t',
            '0' => 0,
            '\\' => b'\\',
            'x' => {
                let digits = [characters.next()?, characters.next()?];
                u8::from_str_radix(&digits.iter().collect::<String>(), 16).ok()?
            }
            _ => return None,
        });
    }
    String::from_utf8(bytes).ok()
}

/// What the library has to say about matches that are given as positions of bytes: each match is a
/// pair, or a list with a pair for the whole and for each group. Of a group the library gives the text.
fn about(text: &str, matches: &[toml::Value]) -> Value {
    let number = |value: &toml::Value| usize::try_from(value.as_integer()?).ok();
    let pair = |value: &toml::Value| {
        let pair = value.as_array()?;
        Some((number(pair.first()?)?, number(pair.get(1)?)?))
    };
    let part = |start: usize, end: usize| text.get(start..end).unwrap();
    let at = |byte: usize| part(0, byte).chars().count();
    let shown = |(start, end): (usize, usize)| json!([at(start), at(end)]);
    let text_of = |span: Option<(usize, usize)>| span.map(|(start, end)| part(start, end));
    let whole: Vec<(usize, usize)> = (matches.iter())
        .map(|found| {
            pair(found)
                .or_else(|| pair(found.as_array()?.first()?))
                .unwrap()
        })
        .collect();
    let groups = matches.first().map(|first| {
        let parts = first.as_array().filter(|_| pair(first).is_none());
        let parts = parts.map(|parts| parts.iter().map(|group| text_of(pair(group))));
        parts.map_or_else(|| vec![text_of(pair(first))], Iterator::collect)
    });
    let mut replaced = String::new();
    let mut pieces = Vec::new();
    let mut last = 0;
    for (start, end) in &whole {
        replaced.extend([part(last, *start), "<", part(*start, *end), ">"]);
        pieces.push(part(last, *start));
        last = *end;
    }
    let end = part(last, text.len());
    pieces.push(end);
    let texts = whole.iter().map(|(start, end)| part(*start, *end));
    json!({
        "matches": whole.iter().map(|span| shown(*span)).collect::<Vec<_>>(),
        "texts": texts.collect::<Vec<_>>(),
        "groups": groups,
        "found": !whole.is_empty(),
        "replaced": replaced + end,
        "split": pieces,
    })
}

#[test]
fn regular_expressions_in_native_programs() {
    report::check(&suite(Target::Native), Target::Native);
}

#[test]
fn regular_expressions_in_a_page() {
    report::check(&suite(Target::Browser), Target::Browser);
}
