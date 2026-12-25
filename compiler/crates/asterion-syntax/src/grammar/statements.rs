//! Blocks and statements (section 4).

use asterion_spec::SpecRule;

use super::expressions::{self, Shape, Value};
use super::{SEMICOLON, items, patterns, types};
use crate::SyntaxKind;
use crate::parser::{Changing, Completed, NO_VALUE, NameCase, Parser, Part, Spacing};

/// Whether the current token makes an assignment of the expression before it.
pub(super) fn at_assignment(p: &Parser<'_>) -> bool {
    p.current().is_assignment() && !p.at_new_statement()
}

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
    let Some(value) = expressions::expr(p) else {
        return;
    };
    if at_assignment(p) {
        p.error(
            SpecRule::EXP_26,
            "the body after `=` is one expression, and an assignment is a statement; write the \
             body in `{ }`",
        );
        let error = value.node.precede(p);
        p.bump();
        expressions::expr(p);
        error.complete(p, SyntaxKind::Error);
        return;
    }
    let statement = value.node.precede(p).complete(p, SyntaxKind::ExprStmt);
    statement.precede(p).complete(p, SyntaxKind::Block);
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
    let brace = p.position().saturating_sub(1);
    p.in_block(|p| {
        p.repeat_until(SyntaxKind::RBrace, |p| {
            if p.at_declaration() && p.is_deeper_than(brace) {
                misplaced_declaration(p);
            } else {
                statement(p);
            }
            p.separator(SEMICOLON, SyntaxKind::RBrace);
        });
    });
    p.expect_anywhere(SyntaxKind::RBrace);
}

/// Reports a declaration in a block, and reads it, so that the block goes on after it.
fn misplaced_declaration(p: &mut Parser<'_>) {
    let word = p.current_text();
    let message = if p.at(SyntaxKind::FnKw) {
        let name = p.text_after();
        format!(
            "a function inside of another one is a closure: write `let {name} = fn(...) {{ ... }}`"
        )
    } else {
        format!("a declaration with `{word}` goes outside of functions")
    };
    p.error(SpecRule::GRM_21, message);
    let error = p.start();
    items::item(p);
    error.complete(p, SyntaxKind::Error);
}

pub(super) fn statement(p: &mut Parser<'_>) {
    if p.at(SyntaxKind::LetKw) || p.foreign_let().is_some() {
        let_statement(p);
    } else if p.at_short_let() {
        let statement = p.start();
        let name = p.current_text().to_owned();
        bind_pat(p);
        p.skip_colon_of_let(&name);
        p.expect(SyntaxKind::Eq);
        expressions::expr(p);
        statement.complete(p, SyntaxKind::LetStmt);
    } else if p.at(SyntaxKind::DeferKw) {
        let defer = p.start();
        p.bump();
        expressions::expr(p);
        defer.complete(p, SyntaxKind::DeferStmt);
    } else if p.at(SyntaxKind::WithKw) && !p.at_recovered_keyword() {
        with_statement(p);
    } else if p.at_declaration_word() {
        p.expected("an expression");
    } else if let Some(Body::Value(value)) = body(p) {
        value.precede(p).complete(p, SyntaxKind::ExprStmt);
    }
}

/// Reads `with f(a)` or `with x, y = f(a)`, which passes the rest of the block to the call
/// (EXP-51). What may follow `with` is checked later, where the call is lowered.
fn with_statement(p: &mut Parser<'_>) {
    let statement = p.start();
    p.bump();
    if has_parameters(p, 0) {
        loop {
            let param = p.start();
            patterns::pattern(p);
            if p.at(SyntaxKind::Colon) {
                types::annotation(p);
            }
            param.complete(p, SyntaxKind::ClosureParam);
            if !p.eat(SyntaxKind::Comma) {
                break;
            }
        }
        p.expect(SyntaxKind::Eq);
    }
    expressions::expr(p);
    statement.complete(p, SyntaxKind::WithStmt);
}

/// Whether a `with` before the token `start` ahead names parameters, because a `=` follows on its
/// line outside of brackets.
fn has_parameters(p: &Parser<'_>, start: usize) -> bool {
    let mut depth = 0_usize;
    let mut ahead = start;
    loop {
        let kind = p.nth(ahead);
        let is_new_line = ahead > start && p.spacing(ahead) == Spacing::NewLine;
        if kind == SyntaxKind::EndOfFile || depth == 0 && is_new_line {
            return false;
        }
        if depth == 0 && kind == SyntaxKind::Eq {
            return true;
        }
        if depth == 0 && kind == SyntaxKind::Semicolon {
            return false;
        }
        if matches!(
            kind,
            SyntaxKind::LParen | SyntaxKind::LBracket | SyntaxKind::LBrace
        ) {
            depth += 1;
        } else if matches!(
            kind,
            SyntaxKind::RParen | SyntaxKind::RBracket | SyntaxKind::RBrace
        ) {
            let Some(outer) = depth.checked_sub(1) else {
                return false;
            };
            depth = outer;
        }
        ahead += 1;
    }
}

/// Whether the `with` at the start of a line goes on with a record update, because a field
/// follows it, as in `with total: 5`, `with total,` or `with total }` (GRM-01). A `with` statement
/// is never followed by that: its parameters end with `=`, and it needs a statement after it.
pub(super) fn continues_update(p: &Parser<'_>) -> bool {
    p.at(SyntaxKind::WithKw)
        && p.nth(1) == SyntaxKind::LowerIdent
        && matches!(
            p.nth(2),
            SyntaxKind::Colon | SyntaxKind::Comma | SyntaxKind::RBrace
        )
        && !has_parameters(p, 1)
}

fn let_statement(p: &mut Parser<'_>) {
    let statement = p.start();
    let start = p.position();
    let is_foreign = p.foreign_let().is_some();
    match p.foreign_let() {
        Some(word) => p.read_foreign_let(word),
        None => p.bump(),
    }
    let mut_is_name =
        p.at(SyntaxKind::MutKw) && matches!(p.nth(1), SyntaxKind::Eq | SyntaxKind::Colon);
    let mut is_name = true;
    let mut changing = None;
    if p.at(SyntaxKind::MutKw) && !mut_is_name {
        p.bump();
        if p.at(SyntaxKind::LowerIdent) {
            bind_pat(p);
        } else if at_let_name(p) {
            keyword_bind(p);
        } else {
            is_name = false;
            changing = Some((let_pattern(p), Changing::All));
        }
    } else if at_let_name(p) {
        keyword_bind(p);
    } else {
        is_name = p.at(SyntaxKind::LowerIdent) && p.nth(1) != SyntaxKind::At
            || p.at(SyntaxKind::Underscore);
        changing = Some((let_pattern(p), Changing::Marked));
    }
    if p.continues_with(SyntaxKind::Colon) {
        types::annotation(p);
    }
    if p.expect(SyntaxKind::Eq) {
        if is_name {
            expressions::expr(p);
        } else {
            p.before_let_else(expressions::expr);
        }
    }
    if let_else(p) {
        // What follows runs only if the pattern fits, as in the block of an `if let`.
        p.nest_rest();
    }
    if let Some((pattern, changing)) = changing.filter(|_| !is_foreign) {
        p.report_mut_in_let(start, pattern, changing);
    }
    statement.complete(p, SyntaxKind::LetStmt);
}

fn let_pattern(p: &mut Parser<'_>) -> Part {
    let start = p.position();
    let is_open = p.at(SyntaxKind::LowerIdent) && p.nth(1) == SyntaxKind::Comma;
    if is_open && has_parameters(p, 0) {
        let tuple = p.start();
        patterns::alternatives(p);
        p.report_open_tuple();
        while p.eat(SyntaxKind::Comma) {
            patterns::alternatives(p);
        }
        tuple.complete(p, SyntaxKind::TuplePat);
    } else {
        patterns::alternatives(p);
    }
    p.part_from(start)
}

/// Reads the block for a value that the pattern of a `let` does not fit (EXP-53). `false` if there
/// is none.
fn let_else(p: &mut Parser<'_>) -> bool {
    if !p.at(SyntaxKind::ElseKw) {
        return false;
    }
    let otherwise = p.start();
    p.bump();
    if p.at(SyntaxKind::LBrace) {
        block(p);
    } else {
        // Without a block, only that is reported, and not that it can go on.
        p.expected("`{`");
    }
    otherwise.complete(p, SyntaxKind::LetElse);
    true
}

/// Reports an `else` after the value of a `let` outside of functions.
pub(super) fn constant_else(p: &mut Parser<'_>) {
    if p.at(SyntaxKind::ElseKw) {
        p.error(
            SpecRule::EXP_53,
            "a `let` outside of functions has no `else`, because there is no code to leave; use \
             `match` to give the value in every case",
        );
        let error = p.start();
        let_else(p);
        error.complete(p, SyntaxKind::Error);
    }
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
    p.check_bound_name();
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
    if !at_assignment(p) {
        return Some(Body::Value(node));
    }
    if !matches!(shape, Shape::Name | Shape::Place) {
        p.error(
            SpecRule::GRM_10,
            "only variables and their fields and elements can be assigned, one with each `=`",
        );
    }
    let assignment = node.precede(p);
    p.bump();
    expressions::expr(p);
    if at_assignment(p) {
        p.error(SpecRule::GRM_10, NO_VALUE);
        let error = p.start();
        p.bump();
        expressions::expr(p);
        error.complete(p, SyntaxKind::Error);
    }
    assignment.complete(p, SyntaxKind::Assignment);
    Some(Body::Assignment)
}
