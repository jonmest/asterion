//! Signed tokens: the cases of Project Wycheproof for JSON Web Signatures and sets of keys, among
//! them the examples of RFC 7520.

use serde_json::{Value, json};

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::{upstream, values};

fn suite() -> Suite {
    let mut cases = Vec::new();
    for file in ["json_web_signature", "json_web_key"] {
        let path = format!("tokens/wycheproof/testvectors_v1/{file}_test.json");
        let all: Value = serde_json::from_slice(&upstream::bytes(&path)).unwrap();
        for group in all.get("testGroups").and_then(Value::as_array).unwrap() {
            let keys = values::words(&keys(group));
            for test in group.get("tests").and_then(Value::as_array).unwrap() {
                cases.push(case(file, group, test, &keys));
            }
        }
    }
    Suite {
        name: "tokens",
        in_pages: false,
        cases,
    }
}

/// The keys that check: the public halves, or those that both sides have.
fn keys(group: &Value) -> Value {
    let key = group.get("public").or(group.get("private")).unwrap();
    if key.get("keys").is_some() {
        key.clone()
    } else {
        json!({ "keys": [key] })
    }
}

fn case(file: &str, group: &Value, test: &Value, keys: &str) -> Case {
    let field = |value: &Value, name: &str| {
        let found = value.get(name).and_then(Value::as_str);
        found.unwrap_or_default().to_owned()
    };
    let token = match test.get("jws") {
        Some(Value::String(token)) => token.clone(),
        other => other.map(Value::to_string).unwrap_or_default(),
    };
    let (kind, comment) = (field(group, "comment"), field(test, "comment"));
    let is_ambiguous = test
        .get("flags")
        .is_some_and(|flags| flags.to_string().contains("Ambiguous"));
    let right = match field(test, "result").as_str() {
        _ if is_ambiguous => Right::Either,
        "valid" => Right::Text("genuine".to_owned()),
        // The signature is right, and the claims are refused after it because of their letters.
        _ if kind == "base64" => Right::RefusedOr("genuine".to_owned()),
        _ => Right::Refused,
    };
    let number = test.get("tcId").unwrap();
    let name = format!("{file} {number} {kind} {comment}");
    Case::new(name, &[keys.as_bytes(), token.as_bytes()], right)
}

#[test]
fn tokens_in_native_programs() {
    report::check(&suite(), Target::Native);
}
