//! Files that break the rules of Protocol Buffers.

use super::make;

/// What is said about a file with this text after `syntax = "proto3";`.
fn problem(text: &str) -> String {
    let text = format!("syntax = \"proto3\";\n{text}");
    match make(&[("a.proto", &text), ("b.proto", "import \"a.proto\";")]) {
        Ok(_) => "none".to_owned(),
        Err(problem) => problem.to_string(),
    }
}

// [PRG-74]
#[test]
fn a_mistake_is_told_with_its_line() {
    let cases = [
        (
            "message A {\n  string a = 1\n}",
            "a.proto:4: expected `;`, found `}`",
        ),
        ("message A { B b = 1; }", "a.proto:2: there is no type `B`"),
        (
            "message A {} message A {}",
            "a.proto:2: `A` is declared twice",
        ),
        (
            "message A { int32 a = 1; int32 b = 1; }",
            "a.proto:2: `b = 1` is declared twice",
        ),
        (
            "message A { int32 a = 19500; }",
            "a.proto:2: a field cannot have the number 19500: use one from 1 to 536870911, but not \
             from 19000 to 19999",
        ),
        (
            "message A { map<double, A> a = 1; }",
            "a.proto:2: `double` cannot be the key of a map: only whole numbers, `bool`, and \
             `string` can",
        ),
        (
            "enum A { B = 1; }",
            "a.proto:2: the first value of the enum `A` has to be 0",
        ),
        (
            "enum A { B = 0; } service S { rpc C(A) returns (A); }",
            "a.proto:2: `A` is not a message",
        ),
        (
            "import \"b.proto\";",
            "b.proto:1: `a.proto` imports itself, directly or through others",
        ),
        (
            "import \"c.proto\";\nmessage A { c.C c = 1; }",
            "a.proto:2: this imports the file `c.proto`, which does not exist",
        ),
        ("message A { \"", "a.proto:2: a text cannot be read"),
        (
            "letter A {}",
            "a.proto:2: expected `message`, `enum`, `service`, or `import`, found `letter`",
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(problem(text), expected);
    }
    // An import that only options need is no mistake.
    assert_eq!(
        problem("import \"c.proto\";\nmessage A { int32 a = 1 [(c.c) = { d: [1] }]; }"),
        "none"
    );
}

// [PRG-74]
#[test]
fn text_that_is_no_file_is_never_a_crash() {
    let words = [
        "message", "A", "{", "}", "oneof", "=", "1", ";", "[", "]", "map", "<", ">", ",", "enum",
        "option", "(", ")", "extend", "group", "rpc", "service", "\"", "/*", "-", ".", "returns",
        "optional", "reserved", "\u{e9}", "\n",
    ];
    let mut state: usize = 7;
    for _ in 0..3000 {
        let mut text = String::new();
        for _ in 0..30 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            text.push_str(words[(state >> 33) % words.len()]);
            text.push(' ');
        }
        drop(problem(&text));
    }
    let deep = "message A { ".repeat(5000);
    assert!(problem(&deep).ends_with("the messages in this file are nested too deeply"));
    let deep = format!("option a = {}", "{ a ".repeat(5000));
    assert!(problem(&deep).ends_with("the messages in this file are nested too deeply"));
}
