//! Mistakes in the form of code: each gives one message, which says what to write (ARC-02).

use asterion_syntax::Entry;

use crate::errors::errors;

/// The errors in `code`, which is a part of a function.
fn found(code: &str) -> Vec<String> {
    let shown = errors(Entry::Fragment, code);
    shown.lines().map(str::to_owned).collect()
}

// [LEX-16], [LEX-17], [ARC-02]
#[test]
fn a_text_over_several_lines_is_one_mistake() {
    let error = "LEX-16 this string is not closed on its line; a text of several lines goes \
                 between `\"\"\"` and `\"\"\"`";
    let cases = [
        ("print_line(\"one\ntwo\")\nlet b = f(\"a\", \"b\")", "1:16"),
        (
            "let a: String = \"It was the best,\nit was the worst\"\n",
            "1:34",
        ),
        // Quotes in the text have a `\`, or stand in pairs.
        ("let a = \"[one]\nname = \\\"b\\\"\n\"\nlet c = 1", "1:15"),
        (
            "let a = \"[one]\nname = \"b\"\nsize = \"c\"\n\"\nlet c = 1",
            "1:15",
        ),
        ("run(sql\"select a\n  from b\", c)\n", "1:17"),
        ("f(\"a ${b}\n${c} d\", e)", "1:10"),
        // Only the quote is missing.
        ("let a = \"abc\nlet b = \"def\"\nf(\"ghi\")", "1:13"),
        ("print_line(\"one)\nprint_line(\"two\")", "1:17"),
        ("f(g(\"one))\nlet a = b", "1:11"),
        (
            "if a { print_line(\"one\") }\nlet b = [\"c]\nlet d = 1",
            "2:13",
        ),
    ];
    for (code, place) in cases {
        assert_eq!(found(code), [format!("{place} {error}")], "{code}");
    }
    let two = "let a = \"abc\nlet b = \"def\nlet c = 1";
    let both = [format!("1:13 {error}"), format!("2:13 {error}")];
    assert_eq!(found(two), both);
}

// [LEX-07], [LEX-23], [ARC-02]
#[test]
fn a_character_without_a_meaning_is_reported_once() {
    for code in ["let a = 1 # one", "let å = 1", "f(a, `b`)", "§"] {
        let unknown = found(code);
        let lexer = unknown.iter().filter(|line| line.contains(" LEX-"));
        assert_eq!(lexer.count(), unknown.len(), "{code}\n{unknown:?}");
    }
    assert_eq!(found("let a = 1 # one").len(), 1);
}

/// The errors in `code`, which is a file.
fn found_in_file(code: &str) -> Vec<String> {
    let shown = errors(Entry::File, code);
    shown.lines().map(str::to_owned).collect()
}

// [GRM-21], [ARC-02]
#[test]
fn a_missing_brace_is_named_by_the_indentation() {
    let cases = [
        // The one inside is open, and not the one of the function.
        (
            "fn one(n: i32) -> i32 {\n  if n > 0 {\n    let m = n + 1\n    m * 2\n\n  n\n}\n\n\
             fn two(n: i32) -> i32 { n }\n",
            "2:12",
        ),
        (
            "fn a() -> String {\n  if n > 0 { \"plus\" else { \"minus\" }\n}\n\nfn b() -> Unit { }\n",
            "2:12",
        ),
        (
            "fn a() -> Unit {\n  for i in 0..3 {\n    if i == 1 {\n      f(i)\n    g(i)\n  }\n}\n",
            "3:15",
        ),
        (
            "fn a() -> Unit {\n  match n {\n    0 => f()\n    1 => {\n      g()\n    _ => h()\n  }\n}\n\n\
             test \"a\" { f() }\n",
            "4:10",
        ),
        (
            "fn a() -> Unit {\n  f(fn(x) {\n    x\n  )\n}\n\npub fn b() -> Unit { }\n",
            "2:11",
        ),
        // That of the function itself.
        (
            "fn a() -> Unit {\n  f()\n\npub fn b() -> Unit { }\n",
            "1:16",
        ),
        ("fn a() -> Unit {\n  f()\n", "1:16"),
        ("test \"a\" {\n  f()\n\ntype A = { x: i32 }\n", "1:10"),
        // Neither is closed.
        (
            "fn a() -> Unit {\n  if b {\n    f(1,\n\nfn c() -> Unit { }\n",
            "2:8",
        ),
        // Declarations with parts, and code that is not indented at all.
        (
            "type A = {\n  x: i32,\n  y: i32,\n\nfn b() -> Unit { }\n",
            "1:10",
        ),
        (
            "effect A {\n  fn b() -> Unit\n\nfn c() -> Unit { }\n",
            "1:10",
        ),
        (
            "impl A for B {\n  fn a(self) -> i32 { 1 }\n\nfn c() -> Unit { }\n",
            "1:14",
        ),
        (
            "impl A for B {\n  fn a(self) -> i32 {\n    if a {\n      1\n    2\n  }\n\n  \
             fn b(self) -> i32 { 1 }\n}\n",
            "3:10",
        ),
        (
            "fn a() -> Unit {\nif b {\nf()\n}\n\nfn c() -> Unit { }\n",
            "1:16",
        ),
        // A value outside of functions.
        (
            "fn a() -> Unit {\n  if b {\n    f()\n}\n\nlet c: i32 = 1\n",
            "2:8",
        ),
    ];
    for (code, place) in cases {
        let expected = format!("{place} GRM-21 this `{{` is never closed with `}}`");
        assert_eq!(found_in_file(code), [expected], "{code}");
        let items = asterion_syntax::parse(code).syntax().children().count();
        let starts = ["fn", "pub", "type", "test", "effect", "impl", "let"];
        let lines = code.lines();
        let declared = lines.filter(|line| starts.iter().any(|start| line.starts_with(start)));
        assert_eq!(items, declared.count(), "{code}");
    }
}

// [GRM-21], [LEX-16], [ARC-02]
#[test]
fn a_missing_brace_leaves_other_mistakes_as_they_are() {
    let brace = |place: &str| format!("{place} GRM-21 this `{{` is never closed with `}}`");
    // Before it, in other functions, and two functions with one.
    let code = "fn a() -> Unit {\n  let b 1\n  if c {\n    f()\n}\n\nfn d() -> Unit {\n  g(\n}\n\n\
                fn e() -> Unit {\n  if c {\n}\n";
    let expected = [
        "2:9 GRM-21 expected `=`, found `1`".to_owned(),
        brace("3:8"),
        "9:1 GRM-21 expected an expression, found `}`".to_owned(),
        brace("12:8"),
    ];
    assert_eq!(found_in_file(code), expected);
    // The `}` is there, but in a text.
    let code = "fn a() -> Unit {\n  if b { print_line(\"c) }\n}\n\nfn d() -> Unit { }\n";
    let found = found_in_file(code);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found.concat().contains("LEX-16"), "{found:?}");
    // Indentation is not looked at where every `{` has its `}`.
    let code =
        "impl A for B {\n  fn a(self) -> i32 {\n    1\n}\nfn b(self) -> i32 {\n1\n  }\n    }\n";
    assert_eq!(found_in_file(code), [""; 0]);
}

// [GRM-21], [ARC-02]
#[test]
fn a_declaration_in_a_function_is_one_mistake() {
    let closure =
        "a function inside of another one is a closure: write `let inner = fn(...) { ... }`";
    let code = "fn outer() -> i32 {\n  fn inner(a: i32) -> i32 { a }\n  inner(1)\n}\n\nfn b() -> Unit { }\n";
    assert_eq!(found_in_file(code), [format!("2:3 GRM-21 {closure}")]);
    let outside = "goes outside of functions";
    for word in [
        "type A = i32",
        "pub fn b() -> Unit { }",
        "import a",
        "test \"a\" { }",
    ] {
        let code = format!("fn outer() -> i32 {{\n  {word}\n  1\n}}\n\nfn b() -> Unit {{ }}\n");
        let start = word.split(' ').next().unwrap();
        let expected = format!("2:3 GRM-21 a declaration with `{start}` {outside}");
        assert_eq!(found_in_file(&code), [expected], "{code}");
    }
}
