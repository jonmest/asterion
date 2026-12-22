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
