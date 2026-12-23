//! CSV: `csv-spectrum`, and cases of our own for the rules of RFC 4180 in `csv/rules.json`.

use serde_json::Value;

use crate::library::suites::cases::{self, Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::{upstream, values};

const FOLDER: &str = "csv/csv-spectrum";

fn suite() -> Suite {
    let mut cases = Vec::new();
    for file in upstream::files(&format!("{FOLDER}/csvs")) {
        let name = file.strip_suffix(".csv").unwrap();
        let input = upstream::bytes(&format!("{FOLDER}/csvs/{file}"));
        let json = upstream::bytes(&format!("{FOLDER}/json/{name}.json"));
        let right = Right::Json(serde_json::from_slice(&json).unwrap());
        cases.push(Case::new(name, &[b"read", &input], right));
    }
    let rules: Vec<Value> = serde_json::from_str(&upstream::text("csv/rules.json")).unwrap();
    for rule in rules {
        let text = |name: &str| rule.get(name).and_then(Value::as_str);
        let name = text("name").unwrap();
        let rows = rule.get("rows").unwrap();
        let right = if rows.is_null() {
            Right::Refused
        } else {
            Right::Json(rows.clone())
        };
        let input = text("csv").unwrap().as_bytes();
        cases.push(Case::new(name, &[b"read rows", input], right));
        if let Some(words) = rows.is_array().then(|| values::words(rows)) {
            let rows = rows.clone();
            cases.push(Case::new(
                format!("{name} written"),
                &[b"write", words.as_bytes()],
                Right::Checked(Box::new(move |text| wrong_when_written(text, &rows))),
            ));
        }
    }
    Suite {
        name: "csv",
        in_pages: true,
        cases,
    }
}

/// What is wrong with CSV that the library wrote, by the rules of RFC 4180.
fn wrong_when_written(answer: &str, right: &Value) -> Option<String> {
    let text: String = serde_json::from_str(answer).unwrap();
    let rows = rows(&text);
    let is_right = rows
        .as_ref()
        .is_some_and(|rows| serde_json::json!(rows) == *right);
    (!is_right).then(|| format!("writes {}, which is {rows:?}", cases::short(&text)))
}

/// The rows of a CSV text, or nothing if it breaks a rule. The last row may have no line end. An
/// empty line is no row, so one with an empty field alone needs quotes.
fn rows(text: &str) -> Option<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if row.is_empty() && rest.starts_with(['\r', '\n']) {
            return None;
        }
        let (field, after) = field(rest)?;
        row.push(field);
        if let Some(next) = after.strip_prefix(',') {
            rest = next;
            continue;
        }
        let next = after.strip_prefix("\r\n").or(after.strip_prefix('\n'));
        rest = if after.is_empty() { "" } else { next? };
        rows.push(row);
        row = Vec::new();
    }
    row.is_empty().then_some(rows)
}

/// The first field of a text, and what comes after it.
fn field(text: &str) -> Option<(String, &str)> {
    let Some(mut rest) = text.strip_prefix('"') else {
        let end = text.find([',', '\r', '\n', '"']).unwrap_or(text.len());
        let (field, after) = text.split_at(end);
        return Some((field.to_owned(), after));
    };
    let mut field = String::new();
    loop {
        let (before, after) = rest.split_once('"')?;
        field.push_str(before);
        let Some(next) = after.strip_prefix('"') else {
            return Some((field, after));
        };
        field.push('"');
        rest = next;
    }
}

#[test]
fn csv_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn csv_in_a_page() {
    report::check(&suite(), Target::Browser);
}
