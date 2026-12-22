//! Creating and updating records, which look like blocks at first.

use asterion_spec::SpecRule;

use super::{SEMICOLON, expressions, statements};
use crate::SyntaxKind;
use crate::parser::{Completed, Context, NameCase, Parser};

/// Reads `{ id, total: 5 }` after the name of a record.
pub(super) fn fields(p: &mut Parser<'_>) {
    let fields = p.start();
    p.bump();
    p.list(SyntaxKind::RBrace, field);
    fields.complete(p, SyntaxKind::RecordExprFields);
}

/// Reads `total: 5`, or `total` for `total: total`.
fn field(p: &mut Parser<'_>) {
    if p.at(SyntaxKind::DotDot) {
        let spread = p.start();
        p.skip_spread();
        expressions::expr(p);
        spread.complete(p, SyntaxKind::Error);
        return;
    }
    let field = p.start();
    let has_name = if p.current().is_keyword_token() {
        p.keyword_name(NameCase::Lower)
    } else {
        p.expect(SyntaxKind::LowerIdent)
    };
    if !has_name {
        return;
    }
    if p.eat(SyntaxKind::Colon) {
        expressions::expr(p);
    }
    field.complete(p, SyntaxKind::RecordExprField);
}

/// Reads `{ a(); b() }` or `{ order with total: 5 }`. Which one it is becomes clear after the first
/// expression.
pub(super) fn block_or_update(p: &mut Parser<'_>) -> Completed {
    let braces = p.start();
    if p.nth(1) == SyntaxKind::LowerIdent && p.nth(2) == SyntaxKind::Colon {
        p.error(
            SpecRule::GRM_21,
            "a record starts with the name of its type, as in `Point { x: 1 }`",
        );
        p.bump();
        p.list(SyntaxKind::RBrace, field);
        return braces.complete(p, SyntaxKind::Error);
    }
    if p.nth(1) == SyntaxKind::DotDot {
        p.bump();
        p.list(SyntaxKind::RBrace, field);
        return braces.complete(p, SyntaxKind::Error);
    }
    p.bump();
    let is_statement = p.at(SyntaxKind::LetKw)
        || p.at(SyntaxKind::DeferKw)
        || p.at(SyntaxKind::WithKw)
        || p.at(SyntaxKind::RBrace)
        || p.at_declaration();
    if !is_statement && first_is_base(p) {
        p.bump();
        p.list(SyntaxKind::RBrace, field);
        return braces.complete(p, SyntaxKind::UpdateExpr);
    }
    statements::rest_of_block(p);
    braces.complete(p, SyntaxKind::Block)
}

/// Reads the first expression. Returns whether `with` follows, which makes it the base of an
/// update. Otherwise it was the first statement of a block.
fn first_is_base(p: &mut Parser<'_>) -> bool {
    p.within(Context::BLOCK, |p| {
        let body = statements::body(p);
        // A `with` at the start of a line starts a statement, unless a field follows it (GRM-01,
        // GRM-02, EXP-51).
        if p.continues_with(SyntaxKind::WithKw) || statements::continues_update(p) {
            if !matches!(body, Some(statements::Body::Value(_))) {
                p.error(SpecRule::GRM_21, "expected a record before `with`");
            }
            return true;
        }
        if let Some(statements::Body::Value(value)) = body {
            value.precede(p).complete(p, SyntaxKind::ExprStmt);
        }
        if body.is_some() {
            p.separator(SEMICOLON, SyntaxKind::RBrace);
        }
        false
    })
}
