//! Scalars of YAML, which are what most files have and what `yaml-test-suite` has few of: which
//! texts are numbers by the core schema of YAML 1.2.2, and which text has to be in quotes so that
//! a reader of YAML 1.1 or 1.2 takes it for a text.

use serde_json::{Value, json};

use crate::library::suites::cases::{self, Case, Check, Right};
use crate::library::suites::{upstream, values};

/// Values by chance as `PyYAML` writes them, stored by `compare.py store`.
fn of_python() -> Vec<Case> {
    let list: Vec<Value> = serde_json::from_str(&upstream::text("yaml/python.json")).unwrap();
    let cases = list.into_iter().enumerate().map(|(index, case)| {
        let yaml = case.get("yaml").and_then(Value::as_str).unwrap();
        let right = Right::Json(case.get("json").unwrap().clone());
        Case::new(
            format!("by python {index}"),
            &[b"read", yaml.as_bytes()],
            right,
        )
    });
    cases.collect()
}

pub(super) fn cases() -> Vec<Case> {
    let mut cases = of_python();
    for (text, right) in read() {
        let name = format!("scalar {}", cases::short(text));
        let yaml = format!("a: {text}\n");
        let right = Right::Json(json!({ "a": right }));
        cases.push(Case::new(name, &[b"read", yaml.as_bytes()], right));
    }
    for (name, yaml, right) in files() {
        let right = Right::Json(right);
        cases.push(Case::new(name, &[b"read", yaml.as_bytes()], right));
    }
    for number in ["8080", "0", "-1", "1000000000000000", "9007199254740991"] {
        let right = number.to_owned();
        let check = move |text: &str| wrong_number(text, &right, |text| !text.contains(['.', 'e']));
        cases.push(written(number, &json_number(number), Box::new(check)));
    }
    for number in ["0.1", "-2.5", "1e300", "5e-324"] {
        let right = number.to_owned();
        // A reader of YAML 1.1 takes `1e300` for a text.
        let check = move |text: &str| wrong_number(text, &right, |text| text.contains('.'));
        cases.push(written(number, &json_number(number), Box::new(check)));
    }
    for text in TEXTS {
        let name = format!("text {}", cases::short(text));
        let check = |yaml: &str| {
            let value = after_name(yaml);
            let is_marked = value.starts_with(['"', '\'', '|', '>']);
            let is_raw =
                value.contains(['\0', '\u{7}', '\u{7f}', '\u{85}', '\u{2028}', '\u{feff}']);
            (!is_marked || is_raw).then(|| format!("writes {}", cases::short(yaml)))
        };
        cases.push(written(&name, &json!(text), Box::new(check)));
        let words = values::words(&json!({ "a": text }));
        let right = Right::Json(json!({ "a": text }));
        let fields: [&[u8]; 2] = [b"write and read", words.as_bytes()];
        cases.push(Case::new(format!("{name} read again"), &fields, right));
    }
    cases
}

fn written(name: &str, value: &Value, check: Check) -> Case {
    let words = values::words(&json!({ "a": value }));
    let fields: [&[u8]; 2] = [b"write", words.as_bytes()];
    Case::new(format!("{name} in YAML"), &fields, Right::Checked(check))
}

fn json_number(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// What stands after the name `a` of the only field.
fn after_name(yaml: &str) -> &str {
    let value = yaml.strip_prefix("a: ").or(yaml.strip_prefix("\"a\": "));
    value.unwrap_or(yaml).trim_end()
}

fn wrong_number(yaml: &str, right: &str, has_form: fn(&str) -> bool) -> Option<String> {
    let text = after_name(yaml);
    let is_right = cases::same_number(text, right) && has_form(text);
    (!is_right).then(|| {
        let written = cases::short(yaml);
        format!("writes {written}, which not every reader takes for {right}")
    })
}

/// Plain scalars and their values.
fn read() -> Vec<(&'static str, Value)> {
    let numbers = [
        ("8080", "8080"),
        ("+12", "12"),
        ("-12", "-12"),
        ("012", "12"),
        ("0o14", "12"),
        ("0xC", "12"),
        ("0xff", "255"),
        ("1e3", "1000"),
        ("1E+3", "1000"),
        ("12.50", "12.5"),
        ("12.", "12"),
        (".5", "0.5"),
        ("-.5", "-0.5"),
        ("9007199254740993", "9007199254740993"),
        ("9223372036854775807", "9223372036854775807"),
    ];
    let numbers = numbers.map(|(text, number)| (text, json_number(number)));
    let texts = [
        "no",
        "yes",
        "on",
        "off",
        "y",
        "n",
        "nULL",
        "tRUE",
        "1_000",
        "0b11",
        "0o8",
        "0xg",
        "1.2.3",
        "12:30",
        "12:30:45",
        "2026-12-22",
        "2026-12-22T09:30:00Z",
        "1e",
        "e3",
        ".",
        "-",
        "+",
        "--1",
        "0.1.",
        "infinity",
        "NaN",
        "it's",
        "a#b",
        "a:b",
        "a,b",
        "[a",
        "http://a.b/c?d=e#f",
        "a\\nb",
    ];
    let texts = texts.into_iter().filter(|text| !["-", "[a"].contains(text));
    let mut all = numbers.to_vec();
    all.extend(texts.map(|text| (text, json!(text))));
    all.extend(["null", "Null", "NULL", "~", ""].map(|text| (text, Value::Null)));
    all.extend(["true", "True", "TRUE"].map(|text| (text, json!(true))));
    all.extend(["false", "False", "FALSE"].map(|text| (text, json!(false))));
    all
}

/// Small files as people have them.
fn files() -> Vec<(&'static str, &'static str, Value)> {
    let two = json!({"name": "it's", "port": 8080});
    vec![
        (
            "file with CRLF",
            "name: it's\r\nport: 8080\r\n",
            two.clone(),
        ),
        (
            "file with a mark of the byte order",
            "\u{feff}name: it's\nport: 8080\n",
            two.clone(),
        ),
        (
            "file with a comment after an apostrophe",
            "name: it's # a comment\nport: 8080\n",
            two.clone(),
        ),
        (
            "file with two comments with apostrophes",
            "# it's\nname: it's\n# don't\nport: 8080 # isn't\n",
            two.clone(),
        ),
        (
            "file with `---` and `...`",
            "---\nname: it's\nport: 8080\n...\n",
            two,
        ),
        (
            "list that is not indented",
            "a:\n- b\n- c\nd: e\n",
            json!({"a": ["b", "c"], "d": "e"}),
        ),
        (
            "merge key",
            "a: &a\n  b: 1\n  c: 2\nd:\n  <<: *a\n  c: 3\n",
            json!({"a": {"b": 1, "c": 2}, "d": {"b": 1, "c": 3}}),
        ),
        (
            "command as a list on one line",
            "command: [\"sh\", \"-c\", 'echo \"it''s\"']\n",
            json!({"command": ["sh", "-c", "echo \"it's\""]}),
        ),
        (
            "script in a block",
            "run: |\n  if [ -e a ]; then\n    echo \"# no comment\"\n  fi\n\nnext: >-\n  a\n  b\n\n  c\n",
            json!({"run": "if [ -e a ]; then\n  echo \"# no comment\"\nfi\n", "next": "a b\nc"}),
        ),
    ]
}

/// Texts that a reader takes for something else if they stand there without quotes.
const TEXTS: [&str; 52] = [
    "",
    " ",
    " a",
    "a ",
    "no",
    "No",
    "yes",
    "on",
    "off",
    "y",
    "N",
    "true",
    "FALSE",
    "null",
    "~",
    "8080",
    "-1",
    "+1",
    "012",
    "0o14",
    "0xff",
    "0b11",
    "1_000",
    "1e3",
    "1.5",
    ".5",
    "5.",
    ".inf",
    "-.INF",
    ".nan",
    "12:30",
    "12:30:45",
    "2026-12-22",
    "2026-12-22T09:30:00Z",
    "<<",
    "=",
    "- a",
    "? a",
    "a: b",
    "a:",
    "a #b",
    "#a",
    "&a",
    "*a",
    "!a",
    "%a",
    "@a",
    "`a`",
    "\"a\"",
    "'a'",
    "a\nb",
    "a\u{0}\u{7}\u{7f}\u{85}\u{a0}\u{2028}\u{feff}b",
];
