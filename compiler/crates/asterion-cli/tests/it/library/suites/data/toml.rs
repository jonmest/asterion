//! TOML: `toml-test`. What our library writes is read by the Rust crate `toml`.

use serde_json::Value;
use toml::value::Datetime;

use crate::library::suites::cases::{self, Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::{program, upstream, values};

const FOLDER: &str = "toml/toml-test/tests";

/// The list of the files that hold for the version of TOML that the library promises.
const LIST: &str = "files-toml-1.0.0";

fn suite() -> Suite {
    let list = upstream::text(&format!("{FOLDER}/{LIST}"));
    let mut cases = Vec::new();
    for file in list.lines() {
        let Some(name) = file.strip_suffix(".toml") else {
            continue;
        };
        let input = upstream::bytes(&format!("{FOLDER}/{file}"));
        if name.starts_with("invalid/") {
            cases.push(Case::new(name, &[b"read", &input], Right::Refused));
            continue;
        }
        let right = upstream::bytes(&format!("{FOLDER}/{name}.json"));
        let right: Value = serde_json::from_slice(&right).unwrap();
        let words = words(&right);
        let expected = right.clone();
        let read = move |text: &str| wrong_when_read(text, &expected);
        let written = move |text: &str| wrong_when_written(text, &right);
        cases.push(Case::new(
            name,
            &[b"read", &input],
            Right::Checked(Box::new(read)),
        ));
        cases.push(Case::new(
            format!("{name} written"),
            &[b"write", words.as_bytes()],
            Right::Checked(Box::new(written)),
        ));
    }
    cases.extend(nothing());
    Suite {
        name: "toml",
        in_pages: true,
        cases,
    }
}

/// TOML has no `null`, so a field without a value is left out. A list with one cannot be written.
fn nothing() -> Vec<Case> {
    let record = "{2 \"61 null \"62 #1";
    let list = "{1 \"61 [2 null #1";
    let right = |text: &str| cases::different(text.trim(), "b = 1");
    vec![
        Case::new(
            "own/a field that is null written",
            &[b"write", record.as_bytes()],
            Right::Checked(Box::new(right)),
        ),
        Case::new(
            "own/a list with null written",
            &[b"write", list.as_bytes()],
            Right::Refused,
        ),
    ]
}

/// The type and the text of a scalar, which the suite writes as `{"type": "integer", "value": "1"}`.
fn scalar(value: &Value) -> Option<(&str, &str)> {
    let fields = value.as_object().filter(|fields| fields.len() == 2)?;
    Some((
        fields.get("type")?.as_str()?,
        fields.get("value")?.as_str()?,
    ))
}

/// The words of a value of the suite for `shared/values.ast`.
fn words(value: &Value) -> String {
    if let Some((kind, text)) = scalar(value) {
        return match kind {
            "bool" => text.to_owned(),
            // The suite leaves out the point of some, by which TOML tells the two types apart.
            "float" if !text.contains(['.', 'e', 'n']) => format!("#{text}.0"),
            "integer" | "float" => format!(
                "#{}",
                text.replace("+inf", "inf")
                    .replace("+nan", "nan")
                    .replace("-nan", "nan")
            ),
            "string" => format!("\"{}", program::hex(text.as_bytes())),
            _ => format!("@{text}"),
        };
    }
    match value {
        Value::Array(items) => {
            let items = items.iter().map(|item| format!(" {}", words(item)));
            format!("[{}{}", items.len(), items.collect::<String>())
        }
        Value::Object(fields) => {
            let count = fields.len();
            let fields = fields.iter().map(|(name, field)| {
                let name = values::words(&Value::String(name.clone()));
                format!(" {name} {}", words(field))
            });
            format!("{{{count}{}", fields.collect::<String>())
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
            panic!("{value} is no value of toml-test")
        }
    }
}

/// What is wrong with a value that the library read.
fn wrong_when_read(text: &str, right: &Value) -> Option<String> {
    let given: Value = serde_json::from_str(text).unwrap();
    difference(&given, right, &|given, kind, right| match kind {
        "bool" => given
            .as_bool()
            .is_some_and(|given| given == (right == "true")),
        "string" => given == right,
        "integer" | "float" => {
            let number = given.get("#").and_then(Value::as_str);
            number.is_some_and(|number| same_float(number, right))
        }
        _ => {
            let given = given
                .get("@")
                .and_then(Value::as_str)
                .and_then(|text| text.parse::<Datetime>().ok());
            given.is_some() && given == right.parse().ok()
        }
    })
}

/// What is wrong with TOML that the library wrote.
fn wrong_when_written(text: &str, right: &Value) -> Option<String> {
    let table: toml::Table = match text.parse() {
        Ok(table) => table,
        Err(problem) => {
            let problem = problem.to_string();
            let reason = problem.lines().last().unwrap_or_default();
            return Some(format!(
                "writes {}, which is wrong: {reason}",
                cases::short(text)
            ));
        }
    };
    let given = tagged(toml::Value::Table(table));
    difference(&given, right, &|given, kind, right| {
        let Some((other, given)) = scalar(given) else {
            return false;
        };
        kind == other
            && match kind {
                "bool" | "string" => given == right,
                "integer" | "float" => same_float(given, right),
                _ => given.parse::<Datetime>().ok() == right.parse().ok(),
            }
    })
}

/// A value of the crate `toml` as the suite writes it.
fn tagged(value: toml::Value) -> Value {
    let (kind, text) = match value {
        toml::Value::Array(items) => return items.into_iter().map(tagged).collect(),
        toml::Value::Table(table) => {
            let fields = table.into_iter().map(|(name, field)| (name, tagged(field)));
            return Value::Object(fields.collect());
        }
        toml::Value::String(text) => ("string", text),
        toml::Value::Integer(number) => ("integer", number.to_string()),
        toml::Value::Float(number) => ("float", number.to_string()),
        toml::Value::Boolean(value) => ("bool", value.to_string()),
        toml::Value::Datetime(time) => (kind_of_time(&time), time.to_string()),
    };
    serde_json::json!({"type": kind, "value": text})
}

fn kind_of_time(time: &Datetime) -> &'static str {
    match (time.date, time.time, time.offset) {
        (Some(_), Some(_), Some(_)) => "datetime",
        (Some(_), Some(_), None) => "datetime-local",
        (Some(_), None, _) => "date-local",
        _ => "time-local",
    }
}

/// `nan` is the same as every other one.
fn same_float(given: &str, right: &str) -> bool {
    let is_nan = |text: &str| text.parse::<f64>().is_ok_and(f64::is_nan);
    cases::same_number(given, right) || is_nan(given) && is_nan(right)
}

/// Compares a scalar with the type and the text that the suite has for it.
type IsSame<'check> = dyn Fn(&Value, &str, &str) -> bool + 'check;

/// The first place where a value is not the right one.
fn difference(given: &Value, right: &Value, is_same: &IsSame<'_>) -> Option<String> {
    if let Some((kind, text)) = scalar(right) {
        let wrong = || {
            format!(
                "gives {}, not the {kind} {}",
                cases::short(&given.to_string()),
                cases::short(text)
            )
        };
        return (!is_same(given, kind, text)).then(wrong);
    }
    let wrong = || {
        format!(
            "gives {}, not {}",
            cases::short(&given.to_string()),
            cases::short(&right.to_string())
        )
    };
    match (given, right) {
        (Value::Array(given), Value::Array(right)) if given.len() == right.len() => {
            let mut pairs = given.iter().zip(right);
            pairs.find_map(|(given, right)| difference(given, right, is_same))
        }
        (Value::Object(given), Value::Object(right)) if given.len() == right.len() => {
            right.iter().find_map(|(name, right)| {
                given
                    .get(name)
                    .map_or_else(|| Some(wrong()), |given| difference(given, right, is_same))
            })
        }
        _ => Some(wrong()),
    }
}

#[test]
fn toml_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn toml_in_a_page() {
    report::check(&suite(), Target::Browser);
}
