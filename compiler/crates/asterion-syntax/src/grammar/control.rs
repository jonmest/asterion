//! `if`, `match`, `handle`, and loops (section 5).

use asterion_spec::SpecRule;

use super::{SEMICOLON_OR_COMMA, atoms, expressions, patterns, statements, types};
use crate::SyntaxKind;
use crate::parser::{Braces, Completed, Context, Parser};

pub(super) fn if_expr(p: &mut Parser<'_>) -> Completed {
    let if_expr = p.start();
    // Also `elif`, which was reported.
    p.bump_as(SyntaxKind::IfKw);
    condition(p);
    statements::block(p);
    if p.at_elif() {
        let message = format!("there is no `{}`; write `else if`", p.current_text());
        p.error_meant(SpecRule::GRM_21, message, "else if");
        p.nested(|p| Some(self::if_expr(p)));
    } else if p.eat(SyntaxKind::ElseKw) {
        if p.at(SyntaxKind::IfKw) {
            p.nested(|p| Some(self::if_expr(p)));
        } else {
            statements::block(p);
        }
    }
    if_expr.complete(p, SyntaxKind::IfExpr)
}

pub(super) fn while_expr(p: &mut Parser<'_>) -> Completed {
    let while_expr = p.start();
    p.bump();
    condition(p);
    statements::block(p);
    while_expr.complete(p, SyntaxKind::WhileExpr)
}

/// Reads an expression, or `let pattern = value`.
fn condition(p: &mut Parser<'_>) {
    if !p.at(SyntaxKind::LetKw) {
        p.in_header(atoms::element);
        return;
    }
    let condition = p.start();
    p.bump();
    patterns::pattern(p);
    if p.expect(SyntaxKind::Eq) {
        p.in_header(expressions::any_expr);
    }
    condition.complete(p, SyntaxKind::LetCondition);
}

pub(super) fn for_expr(p: &mut Parser<'_>) -> Completed {
    let for_expr = p.start();
    p.bump();
    if p.skip_counting_loop() {
        return for_expr.complete(p, SyntaxKind::Error);
    }
    let has_parentheses = p.skip_loop_parenthesis();
    patterns::pattern(p);
    if p.expect(SyntaxKind::InKw) {
        p.in_header(expressions::any_expr);
    }
    if has_parentheses && p.at(SyntaxKind::RParen) {
        p.skip_token();
    }
    statements::block(p);
    for_expr.complete(p, SyntaxKind::ForExpr)
}

pub(super) fn match_expr(p: &mut Parser<'_>) -> Completed {
    let match_expr = p.start();
    p.bump();
    p.in_header(expressions::any_expr);
    arms(p, SyntaxKind::MatchArmList, match_arm);
    match_expr.complete(p, SyntaxKind::MatchExpr)
}

pub(super) fn handle_expr(p: &mut Parser<'_>) -> Completed {
    let handle_expr = p.start();
    p.bump_as(SyntaxKind::HandleKw);
    p.in_header(expressions::any_expr);
    arms(p, SyntaxKind::ClauseList, |p| {
        p.within_clause(clause);
    });
    handle_expr.complete(p, SyntaxKind::HandleExpr)
}

fn arms(p: &mut Parser<'_>, kind: SyntaxKind, arm: fn(&mut Parser<'_>)) {
    let arms = p.start();
    if p.expect_anywhere(SyntaxKind::LBrace) {
        p.within(Context::BLOCK, |p| p.repeat_until(SyntaxKind::RBrace, arm));
        p.expect_anywhere(SyntaxKind::RBrace);
    }
    arms.complete(p, kind);
}

fn match_arm(p: &mut Parser<'_>) {
    let arm = p.start();
    patterns::pattern(p);
    if p.at(SyntaxKind::IfKw) {
        let guard = p.start();
        p.bump();
        debug_assert_eq!(p.braces(), Braces::Allowed, "arms are inside braces");
        expressions::expr(p);
        guard.complete(p, SyntaxKind::Guard);
    }
    result(p);
    arm.complete(p, SyntaxKind::MatchArm);
    p.separator(SEMICOLON_OR_COMMA, SyntaxKind::RBrace);
}

fn clause(p: &mut Parser<'_>) {
    let clause = p.start();
    let kind = if p.eat(SyntaxKind::ReturnKw) {
        patterns::pattern(p);
        SyntaxKind::ReturnClause
    } else {
        types::effect_ref(p);
        if p.expect(SyntaxKind::Dot) {
            p.expect(SyntaxKind::LowerIdent);
        }
        let params = p.start();
        if p.expect(SyntaxKind::LParen) {
            p.list(SyntaxKind::RParen, patterns::pattern);
        }
        params.complete(p, SyntaxKind::PatternList);
        SyntaxKind::Clause
    };
    result(p);
    clause.complete(p, kind);
    p.separator(SEMICOLON_OR_COMMA, SyntaxKind::RBrace);
}

/// Reads `=> body`.
fn result(p: &mut Parser<'_>) {
    if p.expect(SyntaxKind::FatArrow) {
        statements::body(p);
    }
}
