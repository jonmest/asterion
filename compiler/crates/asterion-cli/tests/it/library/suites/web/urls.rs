//! URLs, queries, and forms: web-platform-tests, which checks browsers. The library gives the parts
//! of a URL without `%` codes, so the parts of the suite are compared without them.

use serde_json::{Value, json};

use crate::library::suites::cases::{self, Case, Right};
use crate::library::suites::chance::Chance;
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::{upstream, values};

const FOLDER: &str = "urls/web-platform-tests/url";

fn suite() -> Suite {
    let mut cases = urls();
    cases.extend(names_of_servers());
    cases.extend(queries());
    cases.extend(by_chance());
    Suite {
        name: "urls",
        in_pages: true,
        cases,
    }
}

fn json(file: &str) -> Vec<Value> {
    serde_json::from_slice(&upstream::bytes(&format!("{FOLDER}/{file}"))).unwrap()
}

/// `urltestdata.json`: a URL, alone or as a link on a page.
fn urls() -> Vec<Case> {
    let tests = json("resources/urltestdata.json").into_iter();
    let tests = tests.filter(Value::is_object).enumerate();
    let cases = tests.map(|(index, test)| {
        let text = |name: &str| test.get(name).and_then(Value::as_str);
        let input = text("input").unwrap();
        let right = if text("href").is_some() {
            let right = parts(&test);
            Right::Checked(Box::new(move |text| wrong_parts(text, &right)))
        } else {
            Right::Refused
        };
        let shown = json!(input);
        let mut name = format!("url {index} {shown}");
        let mut fields = vec![b"url".to_vec(), input.as_bytes().to_vec()];
        if let Some(base) = text("base") {
            name = format!("{name} on {base}");
            fields[0] = b"join".to_vec();
            fields.push(base.as_bytes().to_vec());
        }
        Case {
            name,
            fields,
            right,
        }
    });
    cases.collect()
}

/// What is wrong with the parts of a URL. The library keeps a port that is named, also if it is the
/// usual one of the scheme, and a fragment that is empty, which the suite does not show.
fn wrong_parts(text: &str, right: &Value) -> Option<String> {
    let mut given: Value = serde_json::from_str(text).unwrap();
    let is_usual = {
        let field = |name| given.get(name).and_then(Value::as_str);
        let usual = [
            ("http", "80"),
            ("https", "443"),
            ("ws", "80"),
            ("wss", "443"),
            ("ftp", "21"),
        ];
        usual
            .iter()
            .any(|(scheme, port)| field("scheme") == Some(*scheme) && field("port") == Some(*port))
    };
    let is_empty = given.get("fragment").and_then(Value::as_str) == Some("");
    if let Some(fields) = given.as_object_mut() {
        if is_usual {
            fields.insert("port".to_owned(), Value::Null);
        }
        if is_empty {
            fields.insert("fragment".to_owned(), Value::Null);
        }
    }
    cases::difference(&given, right, "")
}

/// The parts of a URL as `urls/ours.ast` writes them.
fn parts(test: &Value) -> Value {
    let field = |name| test.get(name).and_then(Value::as_str).unwrap();
    let port = Some(field("port")).filter(|port| !port.is_empty());
    let path = field("pathname");
    let steps = path.strip_prefix('/').unwrap_or(path).split('/');
    let steps: Vec<String> = steps.map(|step| decoded(step, b'+')).collect();
    let fragment = field("hash")
        .strip_prefix('#')
        .map(|text| decoded(text, b'+'));
    json!({
        "scheme": field("protocol").trim_end_matches(':'),
        "host": field("hostname"),
        "port": port,
        "path": steps,
        "query": pairs(field("search").strip_prefix('?').unwrap_or_default()),
        "fragment": fragment,
    })
}

/// `toascii.json`: names with letters that are not English.
fn names_of_servers() -> Vec<Case> {
    let tests = json("resources/toascii.json").into_iter();
    let cases = tests.filter(Value::is_object).map(|test| {
        let input = test.get("input").and_then(Value::as_str).unwrap();
        let host = test.get("output").and_then(Value::as_str);
        let right = host.map_or(Right::Refused, |host| {
            Right::Json(json!({
                "scheme": "https", "host": host, "port": null, "path": ["x"], "query": [],
                "fragment": null
            }))
        });
        let text = format!("https://{input}/x");
        Case::new(
            format!("host {}", json!(input)),
            &[b"url", text.as_bytes()],
            right,
        )
    });
    cases.collect()
}

/// `urlencoded-parser.any.js`: its first part is a list, some of it in single quotes.
fn queries() -> Vec<Case> {
    let script = upstream::text(&format!("{FOLDER}/urlencoded-parser.any.js"));
    let (list, _) = script.split_once("].forEach(").unwrap();
    let list = format!("{list}]").replace('\'', "\"");
    let tests: Vec<Value> = serde_json::from_str(&list).unwrap();
    let cases = tests.into_iter().map(|test| {
        let input = test.get("input").and_then(Value::as_str).unwrap();
        let right = Right::Json(test.get("output").unwrap().clone());
        Case::new(
            format!("query {}", json!(input)),
            &[b"query", input.as_bytes()],
            right,
        )
    });
    cases.collect()
}

/// Pairs and segments that are written, and have to come out of a reader as they were.
fn by_chance() -> Vec<Case> {
    const CHARACTERS: [char; 20] = [
        'a', 'Z', '0', ' ', '+', '&', '=', '%', '#', '?', '/', ';', '.', '~', '*', '\'', '"', '\n',
        'é', '😀',
    ];
    let mut chance = Chance::new(7);
    let text = |chance: &mut Chance| -> String {
        let count = chance.below(6);
        (0..count).map(|_| CHARACTERS[chance.below(20)]).collect()
    };
    let mut cases = Vec::new();
    for index in 0..200 {
        let count = chance.below(4);
        let pairs: Vec<[String; 2]> = (0..count)
            .map(|_| [text(&mut chance), text(&mut chance)])
            .collect();
        let right = json!(pairs);
        let words = values::words(&right);
        let check = move |query: &str| {
            let given = self::pairs(query);
            (given != right).then(|| format!("writes {query}, which is {given}"))
        };
        cases.push(Case::new(
            format!("query by chance {index} written"),
            &[b"query written", words.as_bytes()],
            Right::Checked(Box::new(check)),
        ));
        let segment = text(&mut chance);
        let input = segment.clone();
        let check = move |written: &str| {
            let is_right = decoded(written, b'+') == segment
                && !written.contains(['/', '?', '#', ' ', '\n', '"']);
            (!is_right).then(|| format!("writes {written} for {segment:?}"))
        };
        cases.push(Case::new(
            format!("segment by chance {index} written"),
            &[b"segment written", input.as_bytes()],
            Right::Checked(Box::new(check)),
        ));
    }
    cases
}

/// The pairs of a query, by the URL Standard.
fn pairs(query: &str) -> Value {
    let pairs = query.split('&').filter(|pair| !pair.is_empty());
    let pairs = pairs.map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        json!([decoded(name, b' '), decoded(value, b' ')])
    });
    pairs.collect()
}

/// A text without its `%` codes, and with `plus` for each `+`: a space in a form.
fn decoded(text: &str, plus: u8) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        let code = after.get(..2).filter(|_| *first == b'%');
        let code = code.and_then(|digits| str::from_utf8(digits).ok());
        let code = code.filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()));
        if let Some(byte) = code.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            bytes.push(byte);
            rest = after.get(2..).unwrap_or_default();
        } else {
            bytes.push(if *first == b'+' { plus } else { *first });
            rest = after;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn urls_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn urls_in_a_page() {
    report::check(&suite(), Target::Browser);
}
