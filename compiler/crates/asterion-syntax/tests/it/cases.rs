//! Small programs in `tests/cases/`, separated by `----`.

use asterion_syntax::{Entry, Parse, SyntaxElement, SyntaxKind, SyntaxNode};

fn split(cases: &'static str) -> impl Iterator<Item = &'static str> {
    cases.trim_end_matches('\n').split("\n----\n")
}

pub(crate) fn assert_valid(entry: Entry, code: &str) -> Parse {
    let parsed = asterion_syntax::parse_as(entry, code);
    assert!(parsed.errors().is_empty(), "{code}\n{:#?}", parsed.errors());
    parsed
}

fn assert_invalid(entry: Entry, code: &str) {
    let parsed = asterion_syntax::parse_as(entry, code);
    assert!(!parsed.errors().is_empty(), "should be rejected:\n{code}");
}

/// The structure of the code without comments, whitespace, and grouping parentheses.
pub(crate) fn meaning(node: &SyntaxNode) -> String {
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

// [TYP-105]
#[test]
fn an_extern_block_declares_types_by_their_names() {
    let code = "extern \"intrinsic\" {\n  /// Values.\n  pub(pkg) type Array[T]\n  type f64\n  \
                fn a() -> i32 does ()\n}\n";
    let parsed = assert_valid(Entry::File, code);
    let nodes = parsed.syntax().descendants();
    let types = nodes.filter(|node| node.kind() == SyntaxKind::BuiltInType);
    assert_eq!(types.count(), 2);
}

// [TYP-104]
#[test]
fn a_function_of_a_trait_can_ask_for_more_of_a_type_of_the_trait() {
    let bound = "trait Iter { fn sum[Self.Item: Zero, T](local self) -> Self.Item }\n";
    let parsed = assert_valid(Entry::File, bound);
    let nodes = parsed.syntax().descendants();
    let bounds = nodes.filter(|node| node.kind() == SyntaxKind::SelfBound);
    assert_eq!(bounds.count(), 1);
    for code in [
        "trait Iter { fn sum[Self.Item](self) -> i32 }\n",
        "trait Iter { fn sum[Self.: Zero](self) -> i32 }\n",
    ] {
        assert_invalid(Entry::File, code);
    }
}

// [FFI-01], [TYP-105]
#[test]
fn only_a_function_and_the_name_of_a_type_are_in_an_extern_block() {
    for code in [
        "extern \"js\" { pub type A = i32 }\n",
        "extern \"js\" { type A { b: i32 } }\n",
        "extern \"js\" { opaque type A }\n",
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

// [EXP-51], [GRM-02]
#[test]
fn with_starts_a_statement_that_may_name_parameters() {
    let tree = |code: &str| meaning(&assert_valid(Entry::Fragment, code).syntax());
    assert_eq!(
        tree("with f(a)\nb"),
        "SourceFile(WithStmt(with CallExpr(NameExpr(f) ArgList(( Arg(NameExpr(a)) )))) \
         ExprStmt(NameExpr(b)))"
    );
    assert_eq!(
        tree("with x, (y, z): T = f(a == b)"),
        "SourceFile(WithStmt(with ClosureParam(BindPat(x)) ClosureParam(TuplePat(( BindPat(y) \
         BindPat(z) )) : PathType(TypeName(T))) = CallExpr(NameExpr(f) ArgList(( \
         Arg(BinaryExpr(NameExpr(a) == NameExpr(b))) )))))"
    );
    // A `with` at the start of a line starts a statement, also after the first one of a block.
    assert_eq!(
        tree("{ a\nwith f(b)\nc }"),
        "SourceFile(ExprStmt(Block({ ExprStmt(NameExpr(a)) WithStmt(with CallExpr(NameExpr(f) \
         ArgList(( Arg(NameExpr(b)) )))) ExprStmt(NameExpr(c)) })))"
    );
    assert_eq!(
        tree("{ a\nwith b, c = f\nc }"),
        "SourceFile(ExprStmt(Block({ ExprStmt(NameExpr(a)) WithStmt(with ClosureParam(BindPat(b)) \
         ClosureParam(BindPat(c)) = NameExpr(f)) ExprStmt(NameExpr(c)) })))"
    );
    assert_eq!(
        tree("{ a\nwith b }"),
        "SourceFile(ExprStmt(Block({ ExprStmt(NameExpr(a)) WithStmt(with NameExpr(b)) })))"
    );
    assert_eq!(
        tree("{ with b\na }"),
        "SourceFile(ExprStmt(Block({ WithStmt(with NameExpr(b)) ExprStmt(NameExpr(a)) })))"
    );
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

/// The statements of each function, as [`meaning`] writes them.
fn function_bodies(code: &str) -> Vec<String> {
    let parsed = assert_valid(Entry::File, code);
    let functions = parsed.syntax().descendants();
    let functions = functions.filter(|node| node.kind() == SyntaxKind::Fn);
    let bodies = functions.filter_map(|function| {
        let body = function
            .children()
            .find(|child| child.kind() == SyntaxKind::Block)?;
        let statements: Vec<String> = body.children().map(|child| meaning(&child)).collect();
        Some(statements.join(" "))
    });
    bodies.collect()
}

// [EXP-26], [GRM-01]
#[test]
fn a_body_after_equals_is_a_block_with_one_expression() {
    let cases = [
        (
            "fn f(x: i32) -> i32 = x * 2",
            "fn f(x: i32) -> i32 { x * 2 }",
        ),
        (
            "fn f(x: i32) -> i32 =\n  x * 2",
            "fn f(x: i32) -> i32 { x * 2 }",
        ),
        (
            "fn f(x: i32) -> i32 = x\n  + 2",
            "fn f(x: i32) -> i32 { x + 2 }",
        ),
        (
            "fn f(x: i32) -> i32 =\n  if x > 0 {\n    1\n  } else {\n    2\n  }\nfn g() -> i32 = 3",
            "fn f(x: i32) -> i32 { if x > 0 { 1 } else { 2 } }\nfn g() -> i32 { 3 }",
        ),
        (
            "fn f(x: i32) -> i32 =\n  match x {\n    0 => 1\n    _ => 2\n  }\nfn g() -> i32 = 3",
            "fn f(x: i32) -> i32 { match x { 0 => 1, _ => 2 } }\nfn g() -> i32 { 3 }",
        ),
        (
            "fn f(x: i32) -> i32 =\n  x\n    |> g\n    |> h\nfn g(x: i32) -> i32 = x",
            "fn f(x: i32) -> i32 { x |> g |> h }\nfn g(x: i32) -> i32 { x }",
        ),
        (
            "pub fn f[T: Ord](a: T) -> T does Log = a",
            "pub fn f[T: Ord](a: T) -> T does Log { a }",
        ),
        (
            "trait A {\n  fn a(self) -> i32\n  fn b(self) -> i32 = 1\n}\n\
             impl A for B { fn a(self) -> i32 = 2 }",
            "trait A {\n  fn a(self) -> i32\n  fn b(self) -> i32 { 1 }\n}\n\
             impl A for B { fn a(self) -> i32 { 2 } }",
        ),
        ("fn f() -> i32 = { 1 }", "fn f() -> i32 { { 1 } }"),
    ];
    for (short, long) in cases {
        let body = function_bodies(short);
        assert!(!body.is_empty(), "{short}");
        assert_eq!(body, function_bodies(long), "{short}");
    }
    // A trait function without a body stays without one.
    assert_eq!(
        function_bodies("trait A {\n  fn a(self) -> i32\n}").len(),
        0
    );
}
