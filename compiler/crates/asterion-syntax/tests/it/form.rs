//! Mistakes in the form of code: each gives one message, which says what to write (ARC-02).

use asterion_syntax::Entry;

use crate::errors::errors;

/// The errors in `code`, which is a part of a function.
fn found(code: &str) -> Vec<String> {
    let shown = errors(Entry::Fragment, code);
    shown.lines().map(str::to_owned).collect()
}

// [LEX-16], [ARC-02]
#[test]
fn an_escape_with_the_number_of_no_character_says_which_numbers_there_are() {
    let error = "LEX-16 `\\u{...}` has the number of a character in hexadecimal digits, from 0 to \
                 10FFFF without D800 to DFFF";
    for escape in ["{D800}", "{110000}", "{1234567890}", "{zz}", "{}", "0041"] {
        let shown = found(&format!("let a = \"\\u{escape}\""));
        assert_eq!(shown, [format!("1:10 {error}")], "{escape}");
    }
    assert_eq!(found("let a = \"\\u{D7FF}\\u{E000}\\u{10FFFF}\""), [""; 0]);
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
        ("print_line(\"one)\nprint_line(\"two\")", "1:16"),
        ("f(g(\"one))\nlet a = b", "1:9"),
        ("f(g(\"one) // c\nlet a = b", "1:15"),
        // What is after it is code, if it closes something: also the start of a block.
        (
            "let a = [\n  P { x: f(\"1) },\n  P { x: f(\"2\") },\n]",
            "2:14",
        ),
        ("if a == \"b {\n  c()\n}\nd()", "1:11"),
        ("f(\"a, \"b\") == g(h(\"c\"))\nd()", "1:23"),
        // And else it is text.
        ("let a = \"f(x)\nlet b = 1", "1:14"),
        ("{\n  let a = \"{ x }\n  b()\n}\nc()", "2:17"),
        (
            "if a { print_line(\"one\") }\nlet b = [\"c]\nlet d = 1",
            "2:12",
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

/// Files with a `{` that is open, and where it is.
const OPEN_BRACES: &[(&str, &str)] = &[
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
    // The one before an `else`, also in a row of them, and after a header of several lines.
    (
        "fn a() -> Unit {\n  if b {\n    f()\n  else {\n    g()\n  }\n}\n",
        "2:8",
    ),
    (
        "fn a() -> Unit {\n  if b {\n    if c { f() }\n  else if d {\n    g()\n  } else {\n    \
         h()\n  }\n}\n",
        "2:8",
    ),
    (
        "fn a() -> Unit {\n  if b\n    && c {\n    f()\n  }\n  if d {\n    g()\n}\n",
        "6:8",
    ),
    (
        "fn a() -> Unit {\n  let b = match c {\n    _ => 1\n\n  let Some(d) =\n    e() else {\n    \
         return\n  }\n}\n",
        "2:19",
    ),
    // A value outside of functions.
    (
        "fn a() -> Unit {\n  if b {\n    f()\n}\n\nlet c: i32 = 1\n",
        "2:8",
    ),
];

// [GRM-21], [ARC-02]
#[test]
fn a_missing_brace_is_named_by_the_indentation() {
    for (code, place) in OPEN_BRACES {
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
    let recursive = "a function inside of another one cannot call itself: move `fn inner(...)` out of this \
                     function, with a parameter for each variable that it uses";
    let code = "fn outer() -> i32 {\n  fn inner(a: i32) -> i32 { if a == 0 { 1 } else { inner(a - 1) } }\n  \
                inner(1)\n}\n";
    assert_eq!(found_in_file(code), [format!("2:3 GRM-21 {recursive}")]);
    let outside = "cannot be inside a function: move it out of the function";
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

/// Expressions with operators for bits, and what the message says.
const BITS: &[(&str, &str)] = &[
    ("a >> 4", "there is no `>>`; write `a.shift_right(4)`"),
    ("a >>> 4", "there is no `>>>`; write `a.shift_right(4)`"),
    (
        "a << b + 1",
        "there is no `<<`; write `a.shift_left(b + 1)`",
    ),
    ("a & 15", "there is no `&`; write `a.bit_and(15)`"),
    ("a | b.c", "there is no `|`; write `a.bit_or(b.c)`"),
    ("a[1] ^ f(b)", "there is no `^`; write `a[1].bit_xor(f(b))`"),
    ("~a", "there is no `~`; write `a.bit_not()`"),
    (
        "a + 1 << 2",
        "there is no `<<`; write `(a + 1).shift_left(2)`",
    ),
    ("-a >> 2", "there is no `>>`; write `(-a).shift_right(2)`"),
    ("a |= 4", "there is no `|=`; write `a = a.bit_or(4)`"),
    (
        "a.b >>= c",
        "there is no `>>=`; write `a.b = a.b.shift_right(c)`",
    ),
    // Several are one mistake, with the order that they have in other languages.
    (
        "a >> 4 & 15",
        "bits have functions and no operators; write `a.shift_right(4).bit_and(15)`",
    ),
    (
        "a | b << 8",
        "bits have functions and no operators; write `a.bit_or(b.shift_left(8))`",
    ),
    (
        "(a >> 8) & 255",
        "bits have functions and no operators; write `a.shift_right(8).bit_and(255)`",
    ),
    (
        "a & ~(b | 1)",
        "bits have functions and no operators; write `a.bit_and(b.bit_or(1).bit_not())`",
    ),
    // Code that is long is not repeated.
    (
        "a >> f(1,\n  2)",
        "there is no `>>`; write `value.shift_right(other)`",
    ),
];

// [TYP-48], [ARC-22]
#[test]
fn operators_for_bits_are_one_mistake_that_shows_the_functions() {
    for (code, message) in BITS {
        assert_eq!(found(code), [format!("1:1 TYP-48 {message}")], "{code}");
        let parsed = asterion_syntax::parse_as(Entry::Fragment, code);
        let fix = parsed.errors()[0].fix.as_ref();
        assert_eq!(fix.is_some(), !code.contains('\n'), "{code}");
        if let Some(fix) = fix {
            assert_eq!(found(&fix.text), [""; 0], "{code}: {}", fix.text);
        }
    }
    let comparison = found("if a & 1 == 0 && b < 2 { c }");
    assert_eq!(
        comparison,
        ["1:4 TYP-48 there is no `&`; write `a.bit_and(1)`"]
    );
    let text = found("\"${a >> 4 & 15}\"");
    assert_eq!(text.len(), 1, "{text:?}");
    for code in [
        "if a < b { c }",
        "match a { 1 | 2 => b, _ => c }",
        "f(a) > -b",
    ] {
        assert_eq!(found(code), [""; 0], "{code}");
    }
}

// [LEX-23], [ARC-22]
#[test]
fn references_are_left_out() {
    let message = "LEX-23 there are no references: a value is passed as it is; leave out the `&`";
    assert_eq!(found("f(&a, 1)"), [format!("1:3 {message}")]);
    assert_eq!(found("f(&mut a)"), [format!("1:3 {message}")]);
    let code = "fn f(a: &String) -> Unit { }\n";
    assert_eq!(found_in_file(code), [format!("1:9 {message}")]);
}

// [GRM-11], [ARC-22]
#[test]
fn an_operator_after_a_pipeline_shows_the_parentheses() {
    for (code, operator, shown) in [
        ("[1] |> double == [2]", "==", "([1] |> double) == [2]"),
        ("a |> f |> g? < b + 1", "<", "(a |> f |> g?) < b + 1"),
        ("a |> f && b == c || d", "&&", "(a |> f) && b == c || d"),
        ("a |> f - 1", "-", "(a |> f) - 1"),
        ("a |> f == b |> g", "==", "(items |> sorted) == other"),
        ("a\n  |> f\n  == b", "==", "(items |> sorted) == other"),
    ] {
        let message = format!("a pipeline before `{operator}` needs parentheses: write `{shown}`");
        assert_eq!(found(code), [format!("1:1 GRM-11 {message}")], "{code}");
        let call = format!("assert({code})");
        assert_eq!(found(&call), [format!("1:8 GRM-11 {message}")], "{call}");
        assert_eq!(found(shown), [""; 0]);
    }
    for code in ["a + b |> f\n-c", "a == b |> f", "f(a |> g, b)"] {
        assert_eq!(found(code), [""; 0], "{code}");
    }
}

// [EXP-46], [EXP-20], [ARC-22]
#[test]
fn a_second_condition_after_let_shows_where_it_goes() {
    let cases = [
        (
            "if let Some(n) = a && n > 2 { f(n) }",
            "1:23 EXP-46",
            "`if let Some(n) = a { if n > 2 { ... } }`",
        ),
        (
            "if let Some(n) = a && n > 2 { f(n) } else { g() }",
            "1:23 EXP-46",
            "`match a { Some(n) if n > 2 => ..., _ => ... }`",
        ),
        (
            "if let Some(n) = a |> f && let Some(m) = b { f(n, m) }",
            "1:28 EXP-46",
            "`if let Some(n) = a |> f { if let Some(m) = b { ... } }`",
        ),
        (
            "if a == 1 && let Some(n) = b { f(n) } else { g() }",
            "1:14 EXP-46",
            "`if a == 1 { if let Some(n) = b { ... } }`, with the `else` after both blocks",
        ),
        (
            "while let Some(n) = f() && n > 2 && a { g(n) }",
            "1:28 EXP-20",
            "`while let Some(n) = f() { if !(n > 2) { break } if !a { break } ... }`",
        ),
        (
            "while a && let Some(n) = f() { g(n) }",
            "1:12 EXP-20",
            "`while a { let Some(n) = f() else { break }; ... }`",
        ),
    ];
    for (code, place, advice) in cases {
        let word = code.split(' ').next().unwrap();
        let message = format!("`{word} let` has one condition, without `&&`: write {advice}");
        assert_eq!(found(code), [format!("{place} {message}")], "{code}");
    }
    for code in [
        "if a && b { c }",
        "if let true = a && b { c }",
        "if let Some(n) = f(a && b) { c }",
        "if let Some(n) = if a && b { c } else { d } { e }",
        "while let Some(n) = match a && b { _ => c } { d }",
    ] {
        assert_eq!(found(code), [""; 0], "{code}");
    }
}

// [EXP-05], [ARC-22]
#[test]
fn mut_in_a_pattern_shows_the_lines_to_write() {
    let one = "`let mut` takes a single name: write";
    let after = "and after it";
    let cases = [
        (
            "let (mut left, mut at) = pair()",
            "let (left_value, at_value)",
            "`let mut left = left_value` and `let mut at = at_value`",
        ),
        (
            "let (mut left, at) = pair()",
            "let (left_value, at)",
            "`let mut left = left_value`",
        ),
        (
            "let mut (left, (at, _)) = pair()",
            "let (left_value, (at_value, _))",
            "`let mut left = left_value` and `let mut at = at_value`",
        ),
        (
            "let mut Point { x, y: high } = p",
            "let Point { x: x_value, y: high_value }",
            "`let mut x = x_value` and `let mut high = high_value`",
        ),
        (
            "let { mut x, .. } = p",
            "let { x: x_value, .. }",
            "`let mut x = x_value`",
        ),
    ];
    for (code, first, then) in cases {
        let errors = found(code);
        let expected = format!("EXP-05 {one} `{first} = ...`, {after} {then}");
        assert_eq!(errors.len(), 1, "{code}\n{errors:?}");
        assert!(errors.concat().ends_with(&expected), "{code}\n{errors:?}");
        // The lines that an editor puts there are what the message says.
        let parsed = asterion_syntax::parse_as(Entry::Fragment, code);
        let fix = parsed.errors()[0].fix.as_ref().unwrap();
        assert_eq!(found(&fix.text), [""; 0], "{}", fix.text);
        assert!(fix.text.starts_with(first), "{}", fix.text);
    }
    let inside = "EXP-05 a name in a pattern has no `mut`: write `n_value` here, and `let mut n = \
                  n_value` in the code after it";
    for (code, place) in [
        ("match a { Some(mut n) => n, None => 0 }", "1:16"),
        ("for mut n in a { f(n) }", "1:5"),
        ("if let Some(mut n) = a { f(n) }", "1:13"),
        ("f(fn(mut n) n)", "1:6"),
    ] {
        assert_eq!(found(code), [format!("{place} {inside}")], "{code}");
    }
}

// [ARC-02], [LEX-05], [LEX-11]
#[test]
fn code_after_a_missing_brace_is_read_as_usual() {
    // In the first function, `if` stands where a name belongs, and a comment before nothing.
    let code = "type A = {\n  x: i32,\n  if: i32,\n\n  /// About nothing.\n\n/// About b.\n\
                fn b(n: i32) -> i32 {\n  if n > 1 { n } else { 1 }\n}\n\nfn c() -> Unit { let if = 1 }\n";
    let found = found_in_file(code);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("1:10 GRM-21"), "{found:?}");
    assert!(found[1].starts_with("12:22 LEX-11"), "{found:?}");
    // A bracket around the code that has no end.
    let code = "let a: B = f(B { x: 1 )\n\npub fn c() -> Unit { }\n";
    let expected = "1:16 GRM-21 this `{` is never closed with `}`";
    assert_eq!(found_in_file(code), [expected]);
}
