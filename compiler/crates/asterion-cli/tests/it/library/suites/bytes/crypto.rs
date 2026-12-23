//! Cryptography: Project Wycheproof, whose cases are the mistakes that others made, and the hashes
//! of the reference implementation of Argon2.

use serde_json::Value;

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

/// The most rounds of PBKDF2 that a test waits for.
const MOST_ROUNDS: u64 = 100_000;

fn suite() -> Suite {
    let mut cases = Vec::new();
    for file in ["aes_gcm", "chacha20_poly1305"] {
        each(file, |name, group, test| {
            cases.extend(hidden(name, group, test));
        });
    }
    for (file, scheme) in [
        ("ecdsa_secp256r1_sha256_p1363", "p256"),
        ("ecdsa_secp384r1_sha384_p1363", "p384"),
        ("ed25519", "ed25519"),
        ("rsa_signature_2048_sha256", "rsa"),
        ("rsa_pss_2048_sha256_mgf1_32", "rsa-pss"),
    ] {
        each(file, |name, group, test| {
            let fields = [
                bytes(group, "publicKeyDer"),
                bytes(test, "msg"),
                bytes(test, "sig"),
            ];
            cases.push(case(name, scheme, &fields, right(test, "right")));
        });
    }
    each("hmac_sha256", |name, group, test| {
        cases.push(tag(name, group, test));
    });
    each("hkdf_sha256", |name, _, test| {
        let size = number(test, "size").to_string().into_bytes();
        let fields = [
            bytes(test, "ikm"),
            bytes(test, "salt"),
            bytes(test, "info"),
            size,
        ];
        cases.push(case(name, "hkdf", &fields, right(test, text(test, "okm"))));
    });
    for (file, kind) in [("x25519", "x25519"), ("ecdh_secp256r1_ecpoint", "p256")] {
        each(file, |name, _, test| {
            let private = of_length(bytes(test, "private"), 32);
            let fields = [private, bytes(test, "public")];
            let right = right(test, text(test, "shared"));
            cases.push(case(name, &format!("agree {kind}"), &fields, right));
        });
    }
    each("pbkdf2_hmacsha256", |name, _, test| {
        cases.extend(slow_key(name, test));
    });
    cases.extend(passwords());
    Suite {
        name: "crypto",
        in_pages: false,
        cases,
    }
}

/// Calls `take` with the name, the group, and the test for each test of a file.
fn each(file: &str, mut take: impl FnMut(&str, &Value, &Value)) {
    let path = format!("crypto/wycheproof/testvectors_v1/{file}_test.json");
    let all: Value = serde_json::from_slice(&upstream::bytes(&path)).unwrap();
    for group in all.get("testGroups").and_then(Value::as_array).unwrap() {
        for test in group.get("tests").and_then(Value::as_array).unwrap() {
            let name = format!("{file} {} {}", number(test, "tcId"), text(test, "comment"));
            take(name.trim_end(), group, test);
        }
    }
}

fn text<'value>(value: &'value Value, name: &str) -> &'value str {
    value.get(name).and_then(Value::as_str).unwrap()
}

fn number(value: &Value, name: &str) -> u64 {
    value.get(name).and_then(Value::as_u64).unwrap()
}

fn bytes(value: &Value, name: &str) -> Vec<u8> {
    let digits = text(value, name).as_bytes().chunks(2);
    let pairs = digits.map(|pair| str::from_utf8(pair).unwrap());
    pairs
        .map(|pair| u8::from_str_radix(pair, 16).unwrap())
        .collect()
}

/// A number as this many bytes: the suite has some with a zero in front, or without one.
fn of_length(bytes: Vec<u8>, length: usize) -> Vec<u8> {
    let start = bytes
        .iter()
        .position(|byte| *byte != 0)
        .unwrap_or(bytes.len());
    if bytes.len() == length {
        return bytes;
    }
    let mut all = vec![0; length.saturating_sub(bytes.len() - start)];
    all.extend(&bytes[start..]);
    all
}

/// `acceptable` is what the suite leaves to each library.
fn right(test: &Value, text_if_valid: &str) -> Right {
    match text(test, "result") {
        "valid" => Right::Text(text_if_valid.to_owned()),
        "invalid" => Right::Refused,
        _ => Right::RefusedOr(text_if_valid.to_owned()),
    }
}

fn case(name: &str, operation: &str, fields: &[Vec<u8>], right: Right) -> Case {
    Case {
        name: name.to_owned(),
        fields: [&[operation.as_bytes().to_vec()], fields].concat(),
        right,
    }
}

/// Bytes that are hidden and opened again.
fn hidden(name: &str, group: &Value, test: &Value) -> Vec<Case> {
    let kind = match (name.starts_with("aes"), number(group, "keySize")) {
        (true, 128) => "AES-128",
        (true, 256) => "AES-256",
        (true, _) => return Vec::new(),
        (false, _) => "ChaCha",
    };
    let name = match number(group, "ivSize") {
        96 => name.to_owned(),
        size => format!("{name}, nonce of {size} bits"),
    };
    let first = [bytes(test, "key"), bytes(test, "iv"), bytes(test, "aad")];
    let made = format!("{}{}", text(test, "ct"), text(test, "tag"));
    let or_none = |digits: &str| {
        if digits.is_empty() {
            "-".to_owned()
        } else {
            digits.to_owned()
        }
    };
    let whole = [bytes(test, "ct"), bytes(test, "tag")].concat();
    let opened = right(test, &or_none(text(test, "msg")));
    let open = [first.as_slice(), &[whole]].concat();
    let mut cases = vec![case(
        &format!("{name}, open"),
        &format!("open {kind}"),
        &open,
        opened,
    )];
    if text(test, "result") == "valid" {
        let seal = [first.as_slice(), &[bytes(test, "msg")]].concat();
        let made = Right::Text(or_none(&made));
        cases.push(case(
            &format!("{name}, seal"),
            &format!("seal {kind}"),
            &seal,
            made,
        ));
    }
    cases
}

/// The library makes whole tags only, so a short one is compared with the start of it.
fn tag(name: &str, group: &Value, test: &Value) -> Case {
    let length = usize::try_from(number(group, "tagSize")).unwrap() / 4;
    let is_valid = text(test, "result") == "valid";
    let right = text(test, "tag").to_owned();
    let check = move |given: &str| {
        let is_same = given.get(..length) == Some(right.as_str());
        (is_same != is_valid).then(|| format!("gives {given} for {right}"))
    };
    let fields = [bytes(test, "key"), bytes(test, "msg")];
    case(name, "hmac", &fields, Right::Checked(Box::new(check)))
}

/// A key made of a password, unless the password is not text, which the library asks for, or it
/// takes too long.
fn slow_key(name: &str, test: &Value) -> Option<Case> {
    let password = bytes(test, "password");
    let rounds = number(test, "iterationCount");
    if str::from_utf8(&password).is_err() || rounds > MOST_ROUNDS {
        return None;
    }
    let rounds = rounds.to_string().into_bytes();
    let length = number(test, "dkLen").to_string().into_bytes();
    let fields = [password, bytes(test, "salt"), rounds, length];
    Some(case(name, "pbkdf2", &fields, right(test, text(test, "dk"))))
}

/// The calls of `hashtest` in `test.c` for version 19 of Argon2id: a password, and a text to keep.
/// The one with 256 MiB is left out.
fn passwords() -> Vec<Case> {
    let source = upstream::text("crypto/argon2/src/test.c");
    let calls = source.split("hashtest(version, ").skip(1);
    let calls = calls.filter_map(|call| {
        let (call, _) = call.split_once(");")?;
        let texts: Vec<&str> = call.split('"').skip(1).step_by(2).collect();
        let [password, _, _, start, end] = texts[..] else {
            return None;
        };
        let is_ours = start.starts_with("$argon2id$v=19$") && !start.contains("m=262144");
        is_ours.then(|| (password, format!("{start}{end}")))
    });
    let mut cases = Vec::new();
    for (index, (password, kept)) in calls.enumerate() {
        let fields = [password.as_bytes().to_vec(), kept.clone().into_bytes()];
        let right = Right::Text("right".to_owned());
        cases.push(case(&format!("argon2 {index}"), "password", &fields, right));
        let fields = [b"passwore".to_vec(), kept.into_bytes()];
        let name = format!("argon2 {index} with another password");
        cases.push(case(&name, "password", &fields, Right::Refused));
    }
    assert!(cases.len() > 10);
    cases
}

#[test]
fn cryptography_in_native_programs() {
    report::check(&suite(), Target::Native);
}
