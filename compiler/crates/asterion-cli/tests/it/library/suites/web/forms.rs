//! Forms with files by RFC 7578 and RFC 2046, and cookies by RFC 6265. There is no public suite in a
//! form that a program can read: the one for cookies is about browsers, which keep them.

use serde_json::{Value, json};

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};

const KIND: &str = "multipart/form-data; boundary=B";

/// One part with a text, whose head is `name`.
const HEAD: &str = "Content-Disposition: form-data; name=\"a\"";

/// A form with these heads and contents.
fn body(parts: &[(&str, &str)]) -> String {
    let parts = parts
        .iter()
        .map(|(head, content)| format!("--B\r\n{head}\r\n\r\n{content}\r\n"));
    format!("{}--B--\r\n", parts.collect::<Vec<_>>().concat())
}

fn suite() -> Suite {
    let mut cases = Vec::new();
    let mut add = |name: &str, kind: &str, body: &str, right: Option<Value>| {
        for operation in ["form", "form in parts"] {
            let fields = [operation.as_bytes(), kind.as_bytes(), body.as_bytes()];
            let right = right.clone().map_or(Right::Refused, Right::Json);
            cases.push(Case::new(format!("{name}, {operation}"), &fields, right));
        }
    };
    for (name, body, right) in right_bodies() {
        add(name, KIND, &body, Some(right));
    }
    for (name, head, right) in right_heads() {
        add(name, KIND, &body(&[(&head, "x")]), Some(right));
    }
    for (name, body) in wrong_bodies() {
        add(name, KIND, &body, None);
    }
    let one = body(&[(HEAD, "x")]);
    let right = json!([["a", null, null, "x"]]);
    for kind in [
        "multipart/form-data; boundary=\"B\"",
        "Multipart/Form-Data; BOUNDARY=B",
        "multipart/form-data; charset=utf-8; boundary=B",
        "multipart/form-data;boundary=B",
        "multipart/form-data; boundary=B; a=b",
    ] {
        add(&format!("the kind {kind}"), kind, &one, Some(right.clone()));
    }
    for kind in [
        "",
        "multipart/form-data",
        "multipart/form-data; boundary=",
        "multipart/form-data; boundary=C",
        "multipart/mixed; boundary=B",
        "application/x-www-form-urlencoded",
    ] {
        add(&format!("the kind `{kind}`"), kind, &one, None);
    }
    cases.extend(written());
    cases.extend(cookies());
    Suite {
        name: "forms",
        in_pages: true,
        cases,
    }
}

fn right_bodies() -> Vec<(&'static str, String, Value)> {
    let file = "Content-Disposition: form-data; name=\"f\"; filename=\"a.txt\"\r\nContent-Type: text/plain";
    let one = |content: &str| json!([["a", null, null, content]]);
    vec![
        ("one part", body(&[(HEAD, "x")]), one("x")),
        ("an empty part", body(&[(HEAD, "")]), one("")),
        (
            "a text and a file",
            body(&[(HEAD, "x"), (file, "y\r\n")]),
            json!([
                ["a", null, null, "x"],
                ["f", "a.txt", "text/plain", "y\r\n"]
            ]),
        ),
        (
            "the same name twice",
            body(&[(HEAD, "x"), (HEAD, "y")]),
            json!([["a", null, null, "x"], ["a", null, null, "y"]]),
        ),
        ("no parts", "--B--\r\n".to_owned(), json!([])),
        (
            "a content like a boundary",
            body(&[(HEAD, "\r\n--A\r\n--\r\n-B--B")]),
            one("\r\n--A\r\n--\r\n-B--B"),
        ),
        (
            "something before the first boundary",
            format!("hello\r\n{}", body(&[(HEAD, "x")])),
            one("x"),
        ),
        (
            "something after the last boundary",
            format!("{}hello", body(&[(HEAD, "x")])),
            one("x"),
        ),
        (
            "no line end at the end",
            body(&[(HEAD, "x")]).trim_end().to_owned(),
            one("x"),
        ),
        (
            "spaces after a boundary",
            body(&[(HEAD, "x")]).replace("--B\r\n", "--B \t\r\n"),
            one("x"),
        ),
    ]
}

/// Heads of a part whose content is `x`.
fn right_heads() -> Vec<(&'static str, String, Value)> {
    let one = json!([["a", null, null, "x"]]);
    vec![
        ("a head in small letters", HEAD.to_lowercase(), one.clone()),
        (
            "a name without quotes",
            "Content-Disposition: form-data; name=a".to_owned(),
            one.clone(),
        ),
        (
            "no space after the semicolon",
            "Content-Disposition:form-data;name=\"a\"".to_owned(),
            one.clone(),
        ),
        (
            "a semicolon in a name",
            "Content-Disposition: form-data; name=\"a;b\"".to_owned(),
            json!([["a;b", null, null, "x"]]),
        ),
        (
            "a name that is not ASCII",
            "Content-Disposition: form-data; name=\"é日\"".to_owned(),
            json!([["é日", null, null, "x"]]),
        ),
        (
            "a quote in a name as browsers write it",
            "Content-Disposition: form-data; name=\"a%22b\"".to_owned(),
            json!([["a\"b", null, null, "x"]]),
        ),
        (
            "a quote in a name after a backslash",
            "Content-Disposition: form-data; name=\"a\\\"b\"".to_owned(),
            json!([["a\"b", null, null, "x"]]),
        ),
        (
            "a file before its name",
            "Content-Disposition: form-data; filename=\"b\"; name=\"a\"".to_owned(),
            json!([["a", "b", null, "x"]]),
        ),
        (
            "another head",
            format!("X-A: b\r\n{HEAD}\r\nContent-Length: 1"),
            one.clone(),
        ),
        (
            "a path as the name of a file",
            format!("{HEAD}; filename=\"../../etc/passwd\""),
            json!([["a", "passwd", null, "x"]]),
        ),
        (
            "a path of Windows as the name of a file",
            format!("{HEAD}; filename=\"C:\\\\dir\\\\b.txt\""),
            json!([["a", "b.txt", null, "x"]]),
        ),
    ]
}

fn wrong_bodies() -> Vec<(&'static str, String)> {
    let one = body(&[(HEAD, "x")]);
    vec![
        ("nothing", String::new()),
        ("no last boundary", one.replace("--B--\r\n", "")),
        (
            "half of the last boundary",
            one.replace("--B--\r\n", "--B-"),
        ),
        (
            "no line end after the head",
            one.replace("\r\n\r\n", "\r\n"),
        ),
        (
            "a head that ends in the middle",
            "--B\r\nContent-Dispo".to_owned(),
        ),
        ("no name", body(&[("Content-Disposition: form-data", "x")])),
        ("no disposition", body(&[("Content-Type: text/plain", "x")])),
        (
            "another disposition",
            body(&[("Content-Disposition: attachment; name=\"a\"", "x")]),
        ),
        (
            "a head without a colon",
            body(&[("Content-Disposition form-data; name=\"a\"", "x")]),
        ),
    ]
}

/// Names that a form has to keep, also those that would end the head of a part.
fn written() -> Vec<Case> {
    let names = ["a", "é日", "a\"b", "a\r\nX: b", "a;b=c", "a\\b", "50%"];
    let cases = names.map(|name| {
        let check = move |text: &str| {
            let given: Value = serde_json::from_str(text).unwrap();
            let name_at =
                |part: usize| given.pointer(&format!("/{part}/0")).and_then(Value::as_str);
            let content = given.pointer("/0/3").and_then(Value::as_str);
            let is_right =
                name_at(0) == Some(name) && name_at(1) == Some(name) && content == Some("a\r\nb");
            (!is_right).then(|| format!("is read as {given}"))
        };
        let fields: [&[u8]; 2] = [b"form written", name.as_bytes()];
        Case::new(
            format!("written with {name:?}"),
            &fields,
            Right::Checked(Box::new(check)),
        )
    });
    cases.into()
}

/// The cookie `a` in a header of a browser, and cookies that the library writes.
fn cookies() -> Vec<Case> {
    let read = [
        ("a=b", Some("b")),
        ("x=y; a=b", Some("b")),
        ("a=b; a=c", Some("b")),
        ("a=", Some("")),
        ("a=b=c", Some("b=c")),
        ("x=y;a=b", Some("b")),
        (" a=b ", Some("b")),
        ("a=\"b\"", Some("\"b\"")),
        ("aa=b", None),
        ("A=b", None),
        ("a", None),
        ("", None),
        ("x=a=b", None),
        ("a=b%20c", Some("b c")),
        ("a=b+c", Some("b+c")),
        ("a =b", None),
    ];
    let read = read.map(|(header, right)| {
        let right = right.map_or(Right::Refused, |right| Right::Text(right.to_owned()));
        Case::new(
            format!("cookie {header:?}"),
            &[b"cookie", header.as_bytes()],
            right,
        )
    });
    let values = [
        "b",
        "",
        "b c",
        "b;c",
        "b,c",
        "\"b\"",
        "b\r\nSet-Cookie: x=y",
        "é",
        "50%",
    ];
    let written = values.map(|value| {
        let check = move |text: &str| {
            let (pair, rest) = text.split_once(';').unwrap_or((text, ""));
            let is_plain = |one: char| one.is_ascii_graphic() && !"\",;\\".contains(one);
            let is_right = pair.starts_with("a=") && pair.chars().all(is_plain);
            let is_safe = ["Path=/", "HttpOnly", "Secure", "SameSite=Lax"]
                .iter()
                .all(|part| rest.contains(part));
            (!is_right || !is_safe).then(|| format!("writes {text}"))
        };
        let fields: [&[u8]; 2] = [b"cookie written", value.as_bytes()];
        Case::new(
            format!("cookie written {value:?}"),
            &fields,
            Right::Checked(Box::new(check)),
        )
    });
    read.into_iter().chain(written).collect()
}

#[test]
fn forms_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn forms_in_a_page() {
    report::check(&suite(), Target::Browser);
}
