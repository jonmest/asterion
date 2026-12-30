//! What holds for all code (TST-06).

use proptest::prelude::{Strategy, prop};
use proptest::{prop_assert, prop_assert_eq, prop_oneof, proptest};

/// Space between two tokens inside brackets, often with a comment.
fn gap() -> impl Strategy<Value = &'static str> {
    prop::sample::select(&[
        "",
        "",
        "",
        " ",
        "\n",
        "\n\n\n",
        " // c\n",
        "\n// c\n",
        " /* c */ ",
    ])
}

fn expression() -> impl Strategy<Value = String> {
    let leaf = prop::sample::select(&[
        "a",
        "order",
        "1",
        "2.5",
        "\"text ${a + b}\"",
        "Order.new",
        "\"\"\"\n  raw\n  \"\"\"",
        "a_rather_long_name_for_a_value",
        "true",
        "?hole",
        ".title",
        ".pool.size",
    ]);
    leaf.prop_map(str::to_owned)
        .prop_recursive(6, 60, 4, |inner| {
            let one = || (gap(), inner.clone(), gap());
            let two = || (gap(), inner.clone(), gap(), gap(), inner.clone(), gap());
            prop_oneof![
                two().prop_map(|(a, x, b, c, y, d)| format!("f({a}{x}{b},{c}{y}{d})")),
                two().prop_map(|(a, x, b, c, y, d)| format!("[{a}{x}{b},{c}{y}{d}]")),
                two().prop_map(|(a, x, b, c, y, d)| format!("({a}{x}{b}+{c}{y}{d})")),
                two().prop_map(|(a, x, b, c, y, d)| format!("({a}{x}{b}||{c}{y}{d})")),
                two().prop_map(|(a, x, b, c, y, d)| format!("({a}{x}{b}-{c}{y}{d})")),
                two().prop_map(|(a, x, b, c, y, d)| format!("{{{a}let x ={b}{x}\n{c}{y}{d}}}")),
                two().prop_map(|(a, x, b, c, y, d)| format!(
                    "if a {{{a}{x}{b}}} else {{{c}{y}{d}}}"
                )),
                two().prop_map(|(a, x, b, c, y, d)| {
                    format!("match a {{{a}A(_) =>{b}{x},{c}_ => {y}{d}}}")
                }),
                two().prop_map(|(a, x, b, c, y, d)| format!("({x}{a}|>{b}g(_,{y}{c}){d}|> h?)")),
                two().prop_map(|(a, x, b, c, y, d)| format!("a{a}.b({x}{b})?{c}.c.d({y}){d}.e()")),
                one().prop_map(|(a, x, b)| format!("f(a, fn(x) {{{a}{x}{b}}})")),
                one().prop_map(|(a, x, b)| format!("f(a) {{{a}{x}{b}}}")),
                one().prop_map(|(a, x, b)| format!("a.div {{{a}{x}{b}}}.e()")),
                one().prop_map(|(a, x, b)| format!("({a}{x}{b})")),
                one().prop_map(|(a, x, b)| format!("f({a}{x}{b})")),
                one().prop_map(|(a, x, b)| format!("a.f({a}{x}{b})")),
                one().prop_map(|(a, x, b)| format!("[{a}{x}{b}]")),
                two().prop_map(|(a, x, b, c, y, d)| { format!("f({a}({x}{b},{c}{y}{d}))") }),
                two().prop_map(|(a, x, b, c, y, d)| { format!("a.b({a}{x}{b}){c}.c({y}{d})") }),
                two().prop_map(|(a, x, b, c, y, d)| {
                    format!("module{a}.b({x}{b}){c}.c({y}{d}).d()")
                }),
                two().prop_map(|(a, x, b, c, y, d)| {
                    format!("handle {x} {{{a}A.b(_) =>{b}{x},{c}A.c() => {y}{d}}}")
                }),
                one().prop_map(|(a, x, b)| format!("R {{{a}x:{b}{x}}}")),
                one().prop_map(|(a, x, b)| format!("{{ ..a, {a}x: {x}{b}}}")),
                two().prop_map(|(a, x, b, c, y, d)| { format!("{{{a}..{x}{b}, x,{c}y: {y}{d}}}") }),
            ]
        })
}

/// Statements of all kinds that blank lines depend on, with gaps between them.
fn block() -> impl Strategy<Value = String> {
    let statement = (0..5_usize, expression(), gap()).prop_map(|(kind, value, gap)| {
        let start = ["let y = ", "with y = ", "with ", "y = ", ""];
        let start = start.get(kind).copied().unwrap_or_default();
        format!("  {start}{value}{gap}\n")
    });
    prop::collection::vec(statement, 1..9).prop_map(|statements| statements.concat())
}

fn import() -> impl Strategy<Value = String> {
    let paths = prop::sample::select(&["std/encoding/json", "std/http", "ui/page", "module"]);
    let names = prop::sample::select(&[
        "",
        "(B, a, A)",
        " (\n  B, // c\n  A)",
        " (\n\n  // c\n\n  B\n  , A,\n) as o",
        " as o",
        " (A_long_name, Another_long_name, a_long_name_too, one_more_long_name, and_a_last_one)",
    ]);
    let end = prop::sample::select(&["\n", "\n\n", " // c\n", "\n// c\n", "\n\n// c\n\n"]);
    (paths, names, end).prop_map(|(path, names, end)| format!("import {path}{names}{end}"))
}

fn declaration() -> impl Strategy<Value = String> {
    let short = prop::sample::select(&[
        "type A = B | C",
        "type A = { a: i32, b: i32 } deriving (Eq)",
        "type A = {\n  /// d\n  a: A,\n  b: B }\n  deriving (Eq)",
        "type A = String deriving (Eq)",
        "/// d\ntype A =\n  /// d\n  | B // c\n  | C\n  deriving (Eq)",
        "let a = 1",
        "effect E { fn a() -> i32; fn b() -> i32 }",
    ]);
    let short = (short, gap()).prop_map(|(short, gap)| format!("{short}{gap}\n"));
    let long = (block(), gap()).prop_map(|(block, gap)| format!("fn f() {{\n{block}}}{gap}\n"));
    prop_oneof![1 => short, 2 => long]
}

fn file() -> impl Strategy<Value = String> {
    let imports = prop::collection::vec(import(), 0..4);
    let declarations = prop::collection::vec(declaration(), 1..4);
    (imports, declarations).prop_map(|(imports, declarations)| {
        format!("{}{}", imports.concat(), declarations.concat())
    })
}

proptest! {
    // [ARC-24]
    #[test]
    fn formatting_keeps_the_code_and_is_stable(text in file()) {
        if asterion_syntax::parse(&text).errors().is_empty() {
            let formatted = asterion_fmt::format(&text);
            prop_assert!(formatted.is_ok(), "{:?}\n{}", formatted, text);
            let formatted = formatted.unwrap();
            prop_assert_eq!(&asterion_fmt::format(&formatted).unwrap(), &formatted, "from\n{}", text);
        }
    }
}

// [ARC-20]
#[test]
fn long_and_deep_code_does_not_crash() {
    let cases = [
        format!("{}a", "a + ".repeat(900)),
        format!("a{}", ".b()".repeat(300)),
        format!("a{}", " |> b".repeat(300)),
        format!("{}a{}", "f(".repeat(150), ")".repeat(150)),
        format!("{}a{}", "f(a, fn() ".repeat(40), ")".repeat(40)),
        format!("{}a{}", "f(a, fn() { b\n".repeat(40), "})".repeat(40)),
        format!("{}a{}", "a == [b, ".repeat(40), "]".repeat(40)),
        format!("{}a{}", "{ ".repeat(150), " }".repeat(150)),
    ];
    for case in cases {
        let text = format!("fn f() -> Unit {{ {case} }}\n");
        assert!(
            asterion_syntax::parse(&text).errors().is_empty(),
            "{:?}",
            asterion_syntax::parse(&text).errors()
        );
        let formatted = asterion_fmt::format(&text).unwrap();
        assert_eq!(asterion_fmt::format(&formatted).unwrap(), formatted);
    }
}
