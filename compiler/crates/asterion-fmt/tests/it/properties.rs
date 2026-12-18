//! What holds for all code (TST-06).

use proptest::prelude::{Just, Strategy, prop};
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
                two().prop_map(|(a, x, b, c, y, d)| format!("({x}{a}|>{b}g({y}{c}){d}|> h()?)")),
                two().prop_map(|(a, x, b, c, y, d)| format!("a{a}.b({x}{b})?{c}.c.d({y}){d}.e()")),
                one().prop_map(|(a, x, b)| format!("f(a, fn(x) {{{a}{x}{b}}})")),
                one().prop_map(|(a, x, b)| format!("f(a) {{{a}{x}{b}}}")),
                one().prop_map(|(a, x, b)| format!("a.div {{{a}{x}{b}}}.e()")),
                one().prop_map(|(a, x, b)| format!("({a}{x}{b})")),
                one().prop_map(|(a, x, b)| format!("R {{{a}x:{b}{x}}}")),
                one().prop_map(|(a, x, b)| format!("{{ a with {a}x: {x}{b}}}")),
            ]
        })
}

fn file() -> impl Strategy<Value = String> {
    let statements = prop::collection::vec((expression(), gap()), 1..4);
    (statements, Just("fn f() -> Unit {\n")).prop_map(|(statements, start)| {
        let body = statements
            .into_iter()
            .map(|(value, gap)| format!("  let y = {value}{gap}\n"));
        format!("{start}{}}}\n", body.collect::<String>())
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
        format!("a{}", " |> b()".repeat(300)),
        format!("{}a{}", "f(".repeat(150), ")".repeat(150)),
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
