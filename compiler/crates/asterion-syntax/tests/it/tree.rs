//! The typed view of the tree, and where comments go.

use asterion_syntax::ast::{AstNode, Expr, Item, SourceFile, Statement};
use asterion_syntax::{SyntaxElement, SyntaxKind};

const CODE: &str = "\
/// About the module.

import domain/order with Order

// Not about the function.

/// Adds numbers.
/// Twice.
pub fn add[T: Add](a: T, b: T) -> T does Log {
  let c = a + b
  c + b
}

type Event =
  /// Money arrived.
  | Paid { /// How much.
      amount: Money }
";

fn file() -> SourceFile {
    let parsed = asterion_syntax::parse(CODE);
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    SourceFile::cast(parsed.syntax()).unwrap()
}

#[test]
fn parts_have_names() {
    let file = file();
    let import = file.imports().next().unwrap();
    let path: Vec<_> = import.path().map(|token| token.text().to_owned()).collect();
    assert_eq!(path, ["domain", "order"]);

    let Some(Item::Fn(function)) = file.items().next() else {
        panic!("expected a function")
    };
    assert_eq!(function.name().unwrap().text(), "add");
    assert!(function.visibility().is_some());
    assert_eq!(function.params().unwrap().params().count(), 2);
    assert_eq!(function.effects().unwrap().effects().count(), 1);

    let statements: Vec<_> = function.body().unwrap().statements().collect();
    let [Statement::LetStmt(first), Statement::ExprStmt(last)] = statements.as_slice() else {
        panic!("expected `let` and an expression")
    };
    assert_eq!(first.value().unwrap().syntax().text(), "a + b");
    let Some(Expr::BinaryExpr(sum)) = last.value() else {
        panic!("expected a sum")
    };
    assert_eq!(sum.left().unwrap().syntax().text(), "c");
    assert_eq!(sum.right().unwrap().syntax().text(), "b");
}

// [LEX-05]
#[test]
fn doc_comments_belong_to_what_follows() {
    let syntax = file().syntax().clone();
    let docs = asterion_syntax::descendant_tokens(&syntax);
    let docs = docs.filter(|token| token.kind() == SyntaxKind::DocComment);
    let parents: Vec<_> = docs
        .filter_map(|token| Some(token.parent()?.kind()))
        .collect();
    let expected = [
        SyntaxKind::SourceFile,
        SyntaxKind::Fn,
        SyntaxKind::Fn,
        SyntaxKind::Variant,
        SyntaxKind::Field,
    ];
    assert_eq!(parents, expected);
}

// [ARC-06], [MOD-01]
#[test]
fn files_are_independent() {
    let alone =
        asterion_syntax::parse("import nowhere/at_all with Missing\nfn f() -> Missing { g() }");
    assert!(alone.errors().is_empty(), "other files are not needed");
}

// [EXP-26]
#[test]
fn a_closure_parameter_is_a_pattern_with_alternatives() {
    let parsed = asterion_syntax::parse("fn f() -> Unit { g(fn(A(x) | B(x), y: i32) x + y) }");
    assert!(parsed.errors().is_empty());
    let parameters = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::ClosureParam);
    let texts: Vec<String> = parameters.map(|node| node.text().to_string()).collect();
    assert_eq!(texts, ["A(x) | B(x)", "y: i32"]);
}

// [ARC-05]
#[test]
fn the_parts_inside_of_a_node_are_counted_without_reading_them() {
    let file = file();
    let is_name = |kind| matches!(kind, SyntaxKind::LowerIdent | SyntaxKind::UpperIdent);
    for item in file.items() {
        let inside = item.syntax().descendants_with_tokens().skip(1);
        let is_counted = |element: &SyntaxElement| match element {
            SyntaxElement::Node(_) => true,
            SyntaxElement::Token(token) => is_name(token.kind()),
        };
        let count = inside.filter(is_counted).count();
        assert!(count > 0);
        assert_eq!(asterion_syntax::count_inside(item.syntax(), is_name), count);
    }
}
