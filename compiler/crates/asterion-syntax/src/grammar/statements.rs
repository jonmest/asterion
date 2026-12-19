//! Blocks and statements (section 4).

use asterion_spec::SpecRule;

use super::expressions::{self, Shape, Value};
use super::{SEMICOLON, patterns, types};
use crate::SyntaxKind;
use crate::parser::{Completed, Context, NameCase, Parser};

/// What [`body`] found.
#[derive(Debug, Clone, Copy)]
pub(super) enum Body {
    Value(Completed),
    Assignment,
}

pub(super) fn block(p: &mut Parser<'_>) {
    let block = p.start();
    if p.expect_anywhere(SyntaxKind::LBrace) {
        rest_of_block(p);
    }
    block.complete(p, SyntaxKind::Block);
}

/// The body of a function: a block, or `=` and one expression. The expression becomes the only
/// statement of a block without braces, so that what comes after sees a block (EXP-26). Without
/// the expression there is no block, and only the missing expression is reported.
pub(super) fn function_body(p: &mut Parser<'_>) {
    if !p.continues_with(SyntaxKind::Eq) {
        return block(p);
    }
    p.bump();
    if let Some(value) = expressions::expr(p) {
        let statement = value.node.precede(p).complete(p, SyntaxKind::ExprStmt);
        statement.precede(p).complete(p, SyntaxKind::Block);
    }
}

/// The body of a `test`, which is a block (MOD-22). After `=`, the expression is read as a body
/// still, so that the mistake gives one error.
pub(super) fn test_body(p: &mut Parser<'_>) {
    if p.continues_with(SyntaxKind::Eq) {
        p.error(
            SpecRule::MOD_22,
            "a test has a block, as in `test \"name\" { ... }`, and no `=`",
        );
    }
    function_body(p);
}

/// Reads statements and the closing brace.
pub(super) fn rest_of_block(p: &mut Parser<'_>) {
    p.within(Context::BLOCK, |p| {
        p.repeat_until(SyntaxKind::RBrace, |p| {
            statement(p);
            p.separator(SEMICOLON, SyntaxKind::RBrace);
        });
    });
    p.expect_anywhere(SyntaxKind::RBrace);
}

pub(super) fn statement(p: &mut Parser<'_>) {
    if p.at(SyntaxKind::LetKw) {
        let_statement(p);
    } else if p.at(SyntaxKind::DeferKw) {
        let defer = p.start();
        p.bump();
        expressions::expr(p);
        defer.complete(p, SyntaxKind::DeferStmt);
    } else if let Some(Body::Value(value)) = body(p) {
        value.precede(p).complete(p, SyntaxKind::ExprStmt);
    }
}

fn let_statement(p: &mut Parser<'_>) {
    let statement = p.start();
    p.bump();
    let mut_is_name =
        p.at(SyntaxKind::MutKw) && matches!(p.nth(1), SyntaxKind::Eq | SyntaxKind::Colon);
    if p.at(SyntaxKind::MutKw) && !mut_is_name {
        p.bump();
        if p.at(SyntaxKind::LowerIdent) {
            bind_pat(p);
        } else if at_let_name(p) {
            keyword_bind(p);
        } else {
            p.error(SpecRule::GRM_21, "`let mut` takes a single name");
            patterns::pattern(p);
        }
    } else if at_let_name(p) {
        keyword_bind(p);
    } else {
        patterns::pattern(p);
    }
    if p.continues_with(SyntaxKind::Colon) {
        types::annotation(p);
    }
    if p.expect(SyntaxKind::Eq) {
        expressions::expr(p);
    }
    statement.complete(p, SyntaxKind::LetStmt);
}

/// Whether a keyword stands at the start of a `let` pattern, where a name belongs.
fn at_let_name(p: &Parser<'_>) -> bool {
    let current = p.current();
    if !current.is_keyword_token() {
        return false;
    }
    let is_self_pattern = current == SyntaxKind::SelfTypeKw
        && matches!(
            p.nth(1),
            SyntaxKind::Dot | SyntaxKind::LParen | SyntaxKind::LBrace
        );
    !is_self_pattern
}

fn bind_pat(p: &mut Parser<'_>) {
    let name = p.start();
    p.bump();
    name.complete(p, SyntaxKind::BindPat);
}

fn keyword_bind(p: &mut Parser<'_>) {
    let name = p.start();
    p.keyword_as_name(NameCase::Lower);
    name.complete(p, SyntaxKind::BindPat);
}

/// An expression or an assignment (GRM-10).
pub(super) fn body(p: &mut Parser<'_>) -> Option<Body> {
    let Value { node, shape } = expressions::expr(p)?;
    if !p.continues_with(SyntaxKind::Eq) {
        return Some(Body::Value(node));
    }
    if !matches!(shape, Shape::Name | Shape::Place) {
        p.error(
            SpecRule::GRM_10,
            "only variables and their fields and elements can be assigned",
        );
    }
    let assignment = node.precede(p);
    p.bump();
    expressions::expr(p);
    assignment.complete(p, SyntaxKind::Assignment);
    Some(Body::Assignment)
}
