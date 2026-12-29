//! Signatures of AWS: `aws-signing-test-suite`, which Amazon keeps for its own clients.

use serde_json::Value;

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

const FOLDER: &str = "signatures/aws-c-auth/tests/aws-signing-test-suite/v4";

fn suite() -> Suite {
    let files = upstream::files(FOLDER);
    let names = files
        .iter()
        .filter_map(|file| file.strip_suffix("/request.txt"));
    Suite {
        name: "signatures",
        in_pages: false,
        cases: names
            .filter(|name| is(&context(name), "normalize"))
            .flat_map(|name| ["header", "query"].map(|place| case(name, place)))
            .collect(),
    }
}

fn context(name: &str) -> Value {
    let text = upstream::text(&format!("{FOLDER}/{name}/context.json"));
    serde_json::from_str(&text).unwrap()
}

/// Whether the context of a case says yes to something. Seven do not want the path in its usual form, which is
/// right for S3 only, and these cases are for another service.
fn is(context: &Value, name: &str) -> bool {
    context.get(name).and_then(Value::as_bool) == Some(true)
}

/// A request that is signed in a header or in its URL.
fn case(name: &str, place: &str) -> Case {
    let file = |file: &str| upstream::text(&format!("{FOLDER}/{name}/{file}"));
    let context = context(name);
    let text = |value: &Value, name: &str| {
        let found = value.get(name).and_then(Value::as_str);
        found.unwrap_or_default().to_owned()
    };
    let keys = context.get("credentials").unwrap();
    let mut request = file("request.txt");
    if is(&context, "sign_body") && place == "header" {
        // The library adds it only for S3, so here the request has it already.
        let signed = file("header-signed-request.txt");
        let digest = signed.lines().find(|line| {
            let name = "x-amz-content-sha256:";
            line.to_ascii_lowercase().starts_with(name)
        });
        request = request.replacen('\n', &format!("\n{}\n", digest.unwrap()), 1);
    }
    let token = if is(&context, "omit_session_token") {
        String::new()
    } else {
        text(keys, "token")
    };
    let fields = [
        place.to_owned(),
        request,
        text(keys, "access_key_id"),
        text(keys, "secret_access_key"),
        token,
        text(&context, "timestamp"),
    ];
    let fields: Vec<&[u8]> = fields.iter().map(String::as_bytes).collect();
    let right = Right::Text(file(&format!("{place}-signature.txt")).trim().to_owned());
    Case::new(format!("{name} {place}"), &fields, right)
}

// [PRG-296]
#[test]
fn signatures_in_native_programs() {
    report::check(&suite(), Target::Native);
}
