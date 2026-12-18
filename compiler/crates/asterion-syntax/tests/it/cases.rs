//! Small programs in `tests/cases/`, separated by `----`.

use asterion_syntax::{Entry, Parse, SyntaxElement, SyntaxKind, SyntaxNode};

fn split(cases: &'static str) -> impl Iterator<Item = &'static str> {
    cases.trim_end_matches('\n').split("\n----\n")
}

fn assert_valid(entry: Entry, code: &str) -> Parse {
    let parsed = asterion_syntax::parse_as(entry, code);
    assert!(parsed.errors().is_empty(), "{code}\n{:#?}", parsed.errors());
    parsed
}

fn assert_invalid(entry: Entry, code: &str) {
    let parsed = asterion_syntax::parse_as(entry, code);
    assert!(!parsed.errors().is_empty(), "should be rejected:\n{code}");
}

/// The structure of the code without comments, whitespace, and grouping parentheses.
fn meaning(node: &SyntaxNode) -> String {
    let mut parts = Vec::new();
    for child in node.children_with_tokens() {
        match child {
            SyntaxElement::Node(child) if child.kind() == SyntaxKind::ParenExpr => {
                parts.extend(child.children().map(|inner| meaning(&inner)));
            }
            SyntaxElement::Node(child) => parts.push(meaning(&child)),
            SyntaxElement::Token(token) if token.kind().is_trivia() => {}
            SyntaxElement::Token(token) if token.kind() == SyntaxKind::Comma => {}
            SyntaxElement::Token(token) => parts.push(token.text().to_owned()),
        }
    }
    format!("{:?}({})", node.kind(), parts.join(" "))
}

// [GRM-02], [GRM-05], [GRM-06], [GRM-07], [GRM-09], [GRM-13], [GRM-15], [GRM-16], [GRM-18]
#[test]
fn valid_statements() {
    for code in split(include_str!("../cases/statements_valid.txt")) {
        assert_valid(Entry::Fragment, code);
    }
}

// [GRM-05]
#[test]
fn the_first_variant_needs_no_bar_when_there_are_several() {
    let variants = |code: &str| {
        let parsed = assert_valid(Entry::File, code);
        let nodes = parsed.syntax().descendants();
        nodes
            .filter(|node| node.kind() == SyntaxKind::Variant)
            .count()
    };
    assert_eq!(variants("type A = B | C"), 2);
    assert_eq!(variants("type A = | B | C"), 2);
    assert_eq!(variants("type A = B(i32) | C { x: i32 } | D"), 3);
    assert_eq!(variants("type A = B\n  | C"), 2);
    // One name alone is another name for a type.
    assert_eq!(variants("type A = B"), 0);
    assert_eq!(variants("type A = B[C]"), 0);
    assert_eq!(variants("type A = | B"), 1);
    // With and without the first bar, the tree is the same apart from the bar.
    let tree = |code: &str| meaning(&assert_valid(Entry::File, code).syntax());
    assert_eq!(
        tree("type A = | B | C(i32)").replacen("| ", "", 1),
        tree("type A = B | C(i32)")
    );
    assert_invalid(Entry::File, "type A = B(i32)");
    assert_invalid(Entry::File, "type A = B |");
}

// [GRM-10], [GRM-11], [GRM-12], [GRM-13], [GRM-14], [GRM-16], [GRM-19], [GRM-21]
#[test]
fn invalid_statements() {
    for code in split(include_str!("../cases/statements_invalid.txt")) {
        assert_invalid(Entry::Fragment, code);
    }
}

// [GRM-04], [GRM-05], [GRM-06], [GRM-07], [GRM-22]
#[test]
fn valid_files() {
    for code in split(include_str!("../cases/files_valid.txt")) {
        assert_valid(Entry::File, code);
    }
}

#[test]
fn invalid_files() {
    for code in split(include_str!("../cases/files_invalid.txt")) {
        assert_invalid(Entry::File, code);
    }
}

// [FFI-01]
#[test]
fn a_function_of_an_extern_block_can_have_a_visibility() {
    let code = "extern \"js\" from \"./page.js\" {\n  pub fn a() -> String does IO\n  \
                pub(pkg) fn b() -> i32 does ()\n  fn c() -> i32 does ()\n}\n";
    let parsed = assert_valid(Entry::File, code);
    let visibilities = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::Visibility)
        .count();
    assert_eq!(visibilities, 2);
}

// [FFI-01]
#[test]
fn only_a_function_can_follow_pub_in_an_extern_block() {
    for code in [
        "extern \"js\" { pub type A = i32 }\n",
        "extern \"js\" { pub }\n",
        "pub extern \"js\" { fn a() -> i32 does () }\n",
        "trait T { pub fn a() -> i32 }\n",
    ] {
        assert_invalid(Entry::File, code);
    }
}

// [GRM-11], [GRM-12], [GRM-17], [LEX-14]
#[test]
fn precedence() {
    for case in split(include_str!("../cases/same_meaning.txt")) {
        let (left, right) = case.split_once("\n====\n").unwrap();
        let [left, right] =
            [left, right].map(|code| meaning(&assert_valid(Entry::Fragment, code).syntax()));
        assert_eq!(left, right);
    }
}

// [GRM-01], [GRM-02], [GRM-03], [LEX-25]
#[test]
fn line_breaks_end_statements() {
    for case in split(include_str!("../cases/statement_count.txt")) {
        let (count, code) = case.split_once("\n====\n").unwrap();
        let found = assert_valid(Entry::Fragment, code)
            .syntax()
            .children()
            .count();
        assert_eq!(found.to_string(), count, "{code}");
    }
}

// [TYP-33]
#[test]
fn there_is_no_type_for_any_value_with_a_trait() {
    assert_invalid(Entry::File, "fn total(shape: dyn Shape) -> f64 { 1.0 }");
    assert_invalid(
        Entry::File,
        "fn all(shapes: List[dyn Shape]) -> f64 { 1.0 }",
    );
    assert_valid(Entry::File, "fn total[T: Shape](shape: T) -> f64 { 1.0 }");
}

/// How many blocks after calls the code has.
fn blocks_after_calls(code: &str) -> usize {
    let parsed = assert_valid(Entry::Fragment, code);
    let nodes = parsed.syntax().descendants();
    nodes
        .filter(|node| node.kind() == SyntaxKind::BlockArg)
        .count()
}

// [EXP-50], [GRM-13], [GRM-23]
#[test]
fn a_block_after_a_call_is_its_last_argument() {
    let tree = |code: &str| meaning(&assert_valid(Entry::Fragment, code).syntax());
    assert_eq!(
        tree("f(a) { b }"),
        "SourceFile(ExprStmt(CallExpr(NameExpr(f) ArgList(( Arg(NameExpr(a)) )) BlockArg(Block({ \
         ExprStmt(NameExpr(b)) })))))"
    );
    assert_eq!(
        tree("div { b }"),
        "SourceFile(ExprStmt(CallExpr(NameExpr(div) BlockArg(Block({ ExprStmt(NameExpr(b)) })))))"
    );
    for code in [
        "f(a) { b }",
        "div { b }",
        "html.div { b }",
        "lock.alone { b }",
        "Ui.section { b }",
        "a.B.c { b }",
        "items.first().each { b }",
        "grid[0].each { b }",
        "let x = f(a) { b }",
    ] {
        assert_eq!(blocks_after_calls(code), 1, "{code}");
    }
    // Between `if` and its block, the block belongs to the `if`.
    for code in [
        "if ready { a }",
        "if is_empty(x) { a }",
        "if a.ready { b } else if ready(a) { c }",
        "if let Some(x) = f(y) { a }",
        "while go(x) { a }",
        "while let Some(x) = next(it) { a }",
        "for x in items { a }",
        "for x in list(items) { a }",
        "match f(x) { _ => 1 }",
        "match x { _ => 1 }",
        "handle run() { return x => x }",
        "f(a)\n{ b }",
        "Order { id: 1 }",
        "order.Status.Paid { amount: 1 }",
    ] {
        assert_eq!(blocks_after_calls(code), 0, "{code}");
    }
    // A `{` on the next line starts a statement of its own.
    assert_eq!(
        assert_valid(Entry::Fragment, "div\n{ b }")
            .syntax()
            .children()
            .count(),
        2
    );
    assert_eq!(blocks_after_calls("if (any { a }) { b }"), 1);
}
