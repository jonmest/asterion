//! `if`, `match`, `handle`, and loops (section 5).

use asterion_spec::SpecRule;

use super::{SEMICOLON_OR_COMMA, atoms, expressions, patterns, statements, types};
use crate::SyntaxKind;
use crate::parser::{Braces, Completed, Conditional, Context, Parser, Part};

pub(super) fn if_expr(p: &mut Parser<'_>) -> Completed {
    let if_expr = p.start();
    // Also `elif`, which was reported.
    p.bump_as(SyntaxKind::IfKw);
    let conditions = conditions(p);
    statements::block(p);
    let has_else = p.at_elif() || p.at(SyntaxKind::ElseKw);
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
    let kind = if has_else {
        Conditional::IfElse
    } else {
        Conditional::If
    };
    p.report_conditions(kind, &conditions);
    if_expr.complete(p, one_let(p, &conditions, SyntaxKind::IfExpr))
}

pub(super) fn while_expr(p: &mut Parser<'_>) -> Completed {
    let while_expr = p.start();
    p.bump();
    let conditions = conditions(p);
    statements::block(p);
    p.report_conditions(Conditional::While, &conditions);
    while_expr.complete(p, one_let(p, &conditions, SyntaxKind::WhileExpr))
}

/// Reads an expression, or `let pattern = value`. Other languages allow several of these with `&&`
/// between them, as in `let Some(n) = a && n > 2`. Then they are the result, and what is not the
/// first `let` is in error nodes.
fn conditions(p: &mut Parser<'_>) -> Vec<Part> {
    let mut conditions = Vec::new();
    if !p.at(SyntaxKind::LetKw) && !p.has_let_after_and() {
        p.in_header(atoms::element);
        return conditions;
    }
    loop {
        let start = p.position();
        if p.at(SyntaxKind::LetKw) {
            let_condition(p);
        } else {
            let error = p.start();
            p.before_next_condition(expressions::any_expr);
            error.complete(p, SyntaxKind::Error);
        }
        conditions.push(p.part_from(start));
        if !p.at(SyntaxKind::AmpAmp) {
            return conditions;
        }
        p.skip_token();
    }
}

fn let_condition(p: &mut Parser<'_>) {
    let condition = p.start();
    p.bump();
    let start = p.position();
    patterns::pattern(p);
    // `true` and a name also fit the value of `a && b`.
    let fits_bool = p.fits_bool(p.part_from(start)) && !p.has_let_after_and();
    if p.expect(SyntaxKind::Eq) {
        if fits_bool {
            p.in_header(expressions::any_expr);
        } else {
            p.before_next_condition(expressions::any_expr);
        }
    }
    condition.complete(p, SyntaxKind::LetCondition);
}

/// The kind of an `if` or a loop: with several `let`, the names of the later ones are missing in its
/// block, so that all of it is an error.
fn one_let(p: &Parser<'_>, conditions: &[Part], kind: SyntaxKind) -> SyntaxKind {
    let lets = conditions.iter().filter(|part| p.starts_with_let(**part));
    if lets.count() > 1 {
        SyntaxKind::Error
    } else {
        kind
    }
}

pub(super) fn for_expr(p: &mut Parser<'_>) -> Completed {
    let for_expr = p.start();
    p.bump();
    if p.skip_counting_loop() {
        return for_expr.complete(p, SyntaxKind::Error);
    }
    let has_parentheses = p.skip_loop_parenthesis();
    patterns::pattern(p);
    let is_pair = p.at(SyntaxKind::Comma);
    if is_pair {
        p.error(
            SpecRule::GRM_21,
            "each element with its position is `for (position, item) in items.enumerate()`, and each \
             entry of a map `for (key, value) in map`",
        );
        p.skip_token();
        patterns::pattern(p);
    }
    let is_colon_for_in = p.skip_colon_for_in();
    if !is_colon_for_in && p.at(SyntaxKind::Colon) {
        if p.nth(1) == SyntaxKind::InKw {
            p.bump();
            p.expected("a type");
        } else {
            types::annotation(p);
        }
    }
    if is_colon_for_in || p.expect(SyntaxKind::InKw) {
        p.in_header(expressions::any_expr);
    }
    if has_parentheses && p.at(SyntaxKind::RParen) {
        p.skip_token();
    }
    statements::block(p);
    let kind = if is_pair {
        SyntaxKind::Error
    } else {
        SyntaxKind::ForExpr
    };
    for_expr.complete(p, kind)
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
