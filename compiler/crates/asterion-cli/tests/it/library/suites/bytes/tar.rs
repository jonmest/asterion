//! Tar files: those that the tests of Go have, with what Go reads in them, and those of `tar/make.py`,
//! which other programs made or which want to do harm.

use serde_json::{Value, json};

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::{upstream, values};

fn suite() -> Suite {
    let mut cases = of_go();
    for (name, files) in list("tar/made/list.json") {
        let bytes = upstream::bytes(&format!("tar/made/{name}"));
        cases.push(Case::new(name, &[b"extract", &bytes], right(&files)));
    }
    let files = json!({"a.txt": "tea", "é": null, "é/日本.txt": "cake ".repeat(500), "empty": ""});
    let given = json!({"a.txt": "tea", "é/日本.txt": "cake ".repeat(500), "empty": ""});
    let words = values::words(&given);
    let written = Case::new("written", &[b"write", words.as_bytes()], Right::Json(files));
    cases.push(written);
    for name in ["../evil", "/evil", "", "a//b", "a/./b", "C:\\evil"] {
        let words = values::words(&json!({ name: "x" }));
        let label = format!("written with the name {name:?}");
        let fields: [&[u8]; 2] = [b"write", words.as_bytes()];
        cases.push(Case::new(label, &fields, Right::Refused));
    }
    Suite {
        name: "tar",
        in_pages: false,
        cases,
    }
}

fn list(path: &str) -> Vec<(String, Value)> {
    let list: Value = serde_json::from_slice(&upstream::bytes(path)).unwrap();
    let entries = list.as_object().unwrap().clone();
    entries.into_iter().collect()
}

fn right(value: &Value) -> Right {
    if value.is_null() {
        Right::Refused
    } else {
        Right::Json(value.clone())
    }
}

/// Entries of which the first one has another value for a key.
fn changed(entries: &Value, key: &str, value: &str) -> Value {
    let mut entries = entries.clone();
    entries[0][key] = json!(value);
    entries
}

/// The files of Go. We read no files with holes.
fn of_go() -> Vec<Case> {
    let cases = list("tar/go/list.json").into_iter().map(|(name, entries)| {
        let bytes = upstream::bytes(&format!("tar/go/{name}"));
        let right = match (name.as_str(), &entries) {
            (_, Value::String(_)) => Right::Refused,
            // Go writes `?` for bytes that are no UTF-8, and we what `Files` has for them.
            ("testdata/gnu-not-utf8.tar", entries) => {
                right(&changed(entries, "name", "hi\080\081\082\083bye"))
            }
            // The date of all files, which Go passes over. GNU tar reads it as we do.
            ("testdata/pax-global-records.tar", _) => Right::Taken,
            // Go 1.7 wrote it wrongly, and Go reads its own mistake. GNU tar reads `foo` as we do.
            ("testdata/invalid-go17.tar", entries) => right(&changed(entries, "name", "foo")),
            (_, entries) => right(entries),
        };
        Case::new(format!("go/{name}"), &[b"read", &bytes], right)
    });
    cases.collect()
}

#[test]
fn tar_files_in_native_programs() {
    report::check(&suite(), Target::Native);
}
