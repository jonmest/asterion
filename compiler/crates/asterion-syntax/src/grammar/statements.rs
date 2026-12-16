//! Blocks and statements (section 4).

use asterion_spec::SpecRule;

use super::expressions::{self, Shape, Value};
use super::{SEMICOLON, patterns, types};
use crate::SyntaxKind;
use crate::parser::{Completed, Context, Parser};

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
    if p.eat(SyntaxKind::MutKw) {
        if p.at(SyntaxKind::LowerIdent) {
            let name = p.start();
            p.bump();
            name.complete(p, SyntaxKind::BindPat);
        } else {
            p.error(SpecRule::GRM_21, "`let mut` takes a single name");
            patterns::pattern(p);
        }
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
