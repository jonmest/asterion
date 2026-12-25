//! Tokens (`design/spec/01-lexical.md`).

use asterion_syntax::{Entry, SyntaxKind};

/// The kinds of all tokens in `code`, without whitespace, if there is no error.
fn kinds(code: &str) -> Vec<SyntaxKind> {
    let parsed = asterion_syntax::parse_as(Entry::Fragment, code);
    assert!(parsed.errors().is_empty(), "{code}: {:?}", parsed.errors());
    asterion_syntax::descendant_tokens(&parsed.syntax())
        .map(|token| token.kind())
        .filter(|kind| *kind != SyntaxKind::Whitespace)
        .collect()
}

/// The rules that `code` breaks.
fn broken_rules(code: &str) -> Vec<&'static str> {
    let parsed = asterion_syntax::parse_as(Entry::Fragment, code);
    parsed
        .errors()
        .iter()
        .map(|error| error.rule.id())
        .collect()
}

// [LEX-12], [LEX-13], [LEX-14]
#[test]
fn numbers() {
    for code in [
        "42",
        "0x2A",
        "0o52",
        "0b101_010",
        "1_000_000",
        "5u8",
        "0xFFu8",
        "7usize",
    ] {
        assert_eq!(kinds(code), [SyntaxKind::Integer], "{code}");
    }
    for code in ["3.14", "1e-9", "2.5E4", "1.0f32", "1_0.5e+3f64"] {
        assert_eq!(kinds(code), [SyntaxKind::Float], "{code}");
    }
    assert_eq!(broken_rules("0x"), ["LEX-12"]);
    assert_eq!(broken_rules("0b2"), ["LEX-12", "LEX-13"]);
    assert_eq!(broken_rules("1i7"), ["LEX-13"]);
    assert_eq!(broken_rules("1f32"), ["LEX-13"]);
    assert_eq!(broken_rules("1.5i32"), ["LEX-14"]);
    assert_eq!(broken_rules("3."), ["GRM-21"]);
}

// [LEX-15], [LEX-16]
#[test]
fn characters_and_escapes() {
    for code in ["'a'", "'å'", r"'\n'", r"'\''", r"'\u{1F600}'"] {
        assert_eq!(kinds(code), [SyntaxKind::Char], "{code}");
    }
    assert!(!kinds(r#""\n\r\t\\\"\$\u{e5}""#).is_empty());
    assert_eq!(broken_rules("''"), ["LEX-15"]);
    assert_eq!(broken_rules("'ab'"), ["LEX-15"]);
    assert_eq!(broken_rules(r#""\q""#), ["LEX-16"]);
    assert_eq!(broken_rules(r#""\'""#), ["LEX-16"]);
    assert_eq!(broken_rules(r#""\u{D800}""#), ["LEX-16"], "half of a pair");
    // How others write a character that nobody sees.
    for escape in ["\\e", "\\x1b", "\\033"] {
        let parsed = asterion_syntax::parse_as(Entry::Fragment, &format!("\"{escape}\""));
        let message = parsed.errors().first().map(|error| error.message.clone());
        assert!(
            message
                .as_ref()
                .is_some_and(|message| message.contains("`\\u{1b}`")),
            "{escape}: {message:?}"
        );
    }
}

// [EXP-29], [LEX-16]
#[test]
fn templates_keep_other_backslashes() {
    let template = [
        SyntaxKind::LowerIdent,
        SyntaxKind::Quote,
        SyntaxKind::StringText,
        SyntaxKind::Quote,
    ];
    for code in [
        r#"regex"\w+@\w+\.com""#,
        r#"regex"\u00e9 \' \é \n \" \\""#,
        r#"regex"\\\d \${x}""#,
    ] {
        assert_eq!(kinds(code), template, "{code}");
    }
    let mixed = r#"regex"\d${"\n"}\w${x}\s""#;
    assert!(broken_rules(mixed).is_empty(), "after a value");
    assert_eq!(broken_rules(r#"regex"\d${"\w"}""#), ["LEX-16"], "a value");
    assert_eq!(
        broken_rules(r#"regex "\w""#),
        ["GRM-01", "LEX-16"],
        "no tag"
    );
    assert_eq!(broken_rules(r#"regex"\u{D800}""#), ["LEX-16"]);
    assert_eq!(broken_rules("regex\"\\\""), ["LEX-16"], "no end");
}

// [LEX-17]
#[test]
fn multiline_strings() {
    let code = "\"\"\"\n  { \"a\": ${x} } $${y} \\n\n  \"\"\"";
    let expected = [
        SyntaxKind::RawQuote,
        SyntaxKind::StringText,
        SyntaxKind::InterpolationStart,
        SyntaxKind::LowerIdent,
        SyntaxKind::InterpolationEnd,
        SyntaxKind::StringText,
        SyntaxKind::RawQuote,
    ];
    assert_eq!(kinds(code), expected);
    assert_eq!(broken_rules("\"\"\"a\n\"\"\""), ["LEX-17"]);
    assert_eq!(broken_rules("\"\"\"\na\"\"\""), ["LEX-17"]);
    assert_eq!(broken_rules("\"\"\"\n${a}\"\"\""), ["LEX-17"]);
}

// [LEX-18], [LEX-19], [LEX-20]
#[test]
fn interpolation_and_templates() {
    let expected = [
        SyntaxKind::LowerIdent,
        SyntaxKind::Quote,
        SyntaxKind::StringText,
        SyntaxKind::InterpolationStart,
        SyntaxKind::UpperIdent,
        SyntaxKind::LBrace,
        SyntaxKind::LowerIdent,
        SyntaxKind::RBrace,
        SyntaxKind::InterpolationEnd,
        SyntaxKind::StringText,
        SyntaxKind::Quote,
    ];
    assert_eq!(kinds("sql\"a { ${A { b }} }\""), expected);
    assert!(kinds("\"$ 5 } ${\"nested ${a}\"}\"").contains(&SyntaxKind::InterpolationEnd));
    assert_eq!(
        broken_rules("sql \"a\""),
        ["GRM-01"],
        "a space ends the template"
    );
}

// [LEX-04], [LEX-06]
#[test]
fn comments() {
    assert_eq!(
        kinds("a // b"),
        [SyntaxKind::LowerIdent, SyntaxKind::LineComment]
    );
    let nested = "/* a /* b */ c */ d";
    assert_eq!(
        kinds(nested),
        [SyntaxKind::BlockComment, SyntaxKind::LowerIdent]
    );
    assert_eq!(broken_rules("/* a /* b */"), ["LEX-06"]);
    assert_eq!(broken_rules("a /* c */ b"), ["GRM-01"]);
    assert!(broken_rules("a /* c\n */ b").is_empty());
}

// [LEX-07], [LEX-08], [LEX-09], [LEX-10]
#[test]
fn names() {
    assert_eq!(kinds("_a1_B"), [SyntaxKind::LowerIdent]);
    assert_eq!(kinds("Order2"), [SyntaxKind::UpperIdent]);
    assert_eq!(kinds("let _ = a").get(1), Some(&SyntaxKind::Underscore));
    assert_eq!(
        kinds("?todo"),
        [SyntaxKind::Question, SyntaxKind::LowerIdent]
    );
    assert_eq!(broken_rules("? todo"), ["GRM-01"]);
    assert_eq!(broken_rules("let å = 1"), ["LEX-07"]);
}

// [LEX-03], [LEX-21], [LEX-22], [LEX-23], [LEX-24]
#[test]
fn whitespace_and_punctuation() {
    assert_eq!(
        kinds("\u{feff}a\t\r\n"),
        [SyntaxKind::ByteOrderMark, SyntaxKind::LowerIdent]
    );
    assert_eq!(kinds("0..=n").get(1), Some(&SyntaxKind::DotDotEq));
    assert_eq!(kinds("a|>b").get(1), Some(&SyntaxKind::PipeGt));
    assert!(broken_rules("a # b").contains(&"LEX-23"));
    assert!(
        !broken_rules("a <> b").is_empty(),
        "there are no custom operators"
    );
}
