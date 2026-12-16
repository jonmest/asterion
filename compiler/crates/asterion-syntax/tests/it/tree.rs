//! The typed view of the tree, and where comments go.

use asterion_syntax::ast::{AstNode, Expr, Item, SourceFile, Statement};
use asterion_syntax::{SyntaxElement, SyntaxKind};

const CODE: &str = "\
/// About the module.

import domain/order.{Order}

// Not about the function.

/// Adds numbers.
/// Twice.
pub fn add[T: Add](a: T, b: T) -> T / {Log} {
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
    let docs = syntax
        .descendants_with_tokens()
        .filter_map(SyntaxElement::into_token);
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
        asterion_syntax::parse("import nowhere/at_all.{Missing}\nfn f() -> Missing { g() }");
    assert!(alone.errors().is_empty(), "other files are not needed");
}

// [GRM-20]
#[test]
fn alternatives_in_closure_parameters_need_parentheses() {
    let parse_closure =
        |closure: &str| asterion_syntax::parse(&format!("fn f() -> Unit {{ g({closure}) }}"));
    assert!(parse_closure("|(A | B)| c").errors().is_empty());
    let without = parse_closure("|A | B| c");
    let closure = without
        .syntax()
        .descendants()
        .find(|node| node.kind() == SyntaxKind::ClosureParamList);
    assert_eq!(
        closure.unwrap().text(),
        "|A |",
        "the second `|` ends the parameters"
    );
    assert!(!without.errors().is_empty());
}
