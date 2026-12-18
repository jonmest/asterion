//! What holds for every text (TST-06).

use asterion_syntax::{Entry, Parse};
use proptest::prelude::{Strategy, any, prop};
use proptest::{prop_assert_eq, prop_oneof, proptest};

/// Pieces that are likely to lead the parser astray.
const PIECES: &[&str] = &[
    "a", "Order", "_", "1", "2.5", "'c'", "\"", "\"\"\"", "${", "\\", "(", ")", "[", "]", "{", "}",
    "|", "||", "|>", "->", "=>", "=", "==", "+", "-", "!", "?", "@", ".", "..", ",", ":", ";", "/",
    " ", "\n", "\n\n", "// c\n", "/// d\n", "/*", "*/", "å", "\u{feff}", "let", "mut", "fn",
    "type", "match", "handle", "if", "else", "for", "in", "while", "return", "defer", "with",
    "pub", "effect", "trait", "impl", "test", "import", "extern", "deriving", "local", "once",
    "self", "Self",
];

fn code() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        9 => prop::sample::select(PIECES).prop_map(str::to_owned),
        1 => any::<char>().prop_map(String::from),
    ];
    let separated = (piece, prop::sample::select(&["", " "]));
    prop::collection::vec(separated, 0..80).prop_map(|pieces| {
        pieces
            .into_iter()
            .map(|(piece, space)| piece + space)
            .collect()
    })
}

fn errors_are_inside(parsed: &Parse, text: &str) -> bool {
    let is_boundary = |offset: usize| text.is_char_boundary(offset);
    parsed.errors().iter().all(|error| {
        is_boundary(error.range.start().into()) && is_boundary(error.range.end().into())
    })
}

proptest! {
    // [ARC-02], [ARC-05], [LEX-01]
    #[test]
    fn the_tree_prints_back_to_the_text(text in code()) {
        for entry in [Entry::File, Entry::Fragment, Entry::Signatures] {
            let parsed = asterion_syntax::parse_as(entry, &text);
            prop_assert_eq!(parsed.syntax().text().to_string(), text.as_str());
            prop_assert_eq!(errors_are_inside(&parsed, &text), true);
        }
    }

    #[test]
    fn any_text_at_all_is_read(text in any::<String>()) {
        prop_assert_eq!(asterion_syntax::parse(&text).syntax().text().to_string(), text);
    }
}

// [ARC-20]
#[test]
fn deep_nesting_is_an_error_and_not_a_crash() {
    let many = 20_000;
    let closures = "fn() ".repeat(many);
    let types = format!("fn f(x: {}) -> A {{}}", "local ( ".repeat(many));
    let cases = [
        "(".repeat(many),
        "{".repeat(many),
        "-".repeat(many),
        "a + ".repeat(many),
        "a.".repeat(many),
        "a(".repeat(many),
        "if a {} else ".repeat(many),
        "\"${".repeat(many),
        "match a { _ => ".repeat(many),
        format!("let {}", "(".repeat(many)),
        format!("let {}", "a @ ".repeat(many)),
        "a |> b()".replace("|>", &"|> b() ".repeat(many)),
        closures,
        types,
    ];
    for text in cases {
        let parsed = asterion_syntax::parse_as(Entry::Fragment, &text);
        let start: String = text.chars().take(20).collect();
        assert!(parsed.syntax().text() == text.as_str(), "{start}");
        let rules: Vec<_> = parsed
            .errors()
            .iter()
            .map(|error| error.rule.id())
            .collect();
        assert!(rules.contains(&"ARC-20"), "{start}: {rules:?}");
    }
}
