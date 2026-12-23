//! YAML: `yaml-test-suite`, and scalars of our own.

use serde_json::{Deserializer, Value};

use super::yaml_scalars;
use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::{upstream, values};

const FOLDER: &str = "yaml/yaml-test-suite";

/// A folder with `error` has to be refused. One with `in.json` has to give the values there, and is
/// also written and read again. The others have values that JSON does not have, such as a map as the
/// name of a field: they have to be taken.
fn suite() -> Suite {
    let files = upstream::files(FOLDER);
    let mut cases = Vec::new();
    for name in files
        .iter()
        .filter_map(|file| file.strip_suffix("/in.yaml"))
    {
        let input = upstream::bytes(&format!("{FOLDER}/{name}/in.yaml"));
        let has = |file: &str| files.contains(&format!("{name}/{file}"));
        if has("error") {
            cases.push(Case::new(name, &[b"read all", &input], Right::Refused));
        } else if has("in.json") {
            cases.extend(with_values(name, &input));
        } else {
            cases.push(Case::new(name, &[b"read all", &input], Right::Taken));
        }
    }
    cases.extend(yaml_scalars::cases());
    Suite {
        name: "yaml",
        in_pages: true,
        cases,
    }
}

fn with_values(name: &str, input: &[u8]) -> Vec<Case> {
    let json = upstream::text(&format!("{FOLDER}/{name}/in.json"));
    let documents: Vec<Value> = Deserializer::from_str(&json)
        .into_iter()
        .map(Result::unwrap)
        .collect();
    let mut cases = Vec::new();
    for (index, value) in documents.iter().enumerate() {
        let number = if index == 0 {
            String::new()
        } else {
            format!(" {}", index + 1)
        };
        cases.push(Case::new(
            format!("{name} written{number}"),
            &[b"write and read", values::words(value).as_bytes()],
            Right::Json(value.clone()),
        ));
    }
    cases.push(match <[Value; 1]>::try_from(documents) {
        Ok([value]) => Case::new(name, &[b"read", input], Right::Json(value)),
        Err(all) => Case::new(name, &[b"read all", input], Right::Json(Value::Array(all))),
    });
    cases
}

#[test]
fn yaml_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn yaml_in_a_page() {
    report::check(&suite(), Target::Browser);
}
