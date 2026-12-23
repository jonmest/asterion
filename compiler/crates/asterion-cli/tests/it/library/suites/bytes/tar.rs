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

/// The files of Go. We read no files with holes.
fn of_go() -> Vec<Case> {
    let cases = list("tar/go/list.json").into_iter().map(|(name, entries)| {
        let bytes = upstream::bytes(&format!("tar/go/{name}"));
        let right = match &entries {
            Value::String(_) => Right::Refused,
            entries => right(entries),
        };
        Case::new(format!("go/{name}"), &[b"read", &bytes], right)
    });
    cases.collect()
}

#[test]
fn tar_files_in_native_programs() {
    report::check(&suite(), Target::Native);
}
