//! Calls, and the block that can follow them (EXP-50, GRM-23).

use asterion_spec::SpecRule;

use super::atoms::{self, Arguments};
use super::expressions::{self, Value};
use super::{records, statements};
use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::{Braces, Commas, NameCase, Parser, Spacing};

/// Whether a `{` here would be a block after a call: it is on the same line, and not the one that
/// starts the block of an `if` or a loop (GRM-13).
pub(super) fn at_block(p: &Parser<'_>) -> bool {
    p.at(SyntaxKind::LBrace) && p.spacing(0) != Spacing::NewLine && p.braces() == Braces::Allowed
}

/// What comes after a block after a call in a header, and never after the body of an `if` or a loop.
const AFTER_BLOCK: TokenSet = TokenSet::new(&[
    SyntaxKind::LBrace,
    SyntaxKind::EqEq,
    SyntaxKind::BangEq,
    SyntaxKind::Lt,
    SyntaxKind::LtEq,
    SyntaxKind::Gt,
    SyntaxKind::GtEq,
    SyntaxKind::AmpAmp,
    SyntaxKind::PipePipe,
]);

/// Whether a `{` here, between `if`, `match`, `for`, `while`, or `handle` and its body, is most
/// likely a block after a call that a person wrote there: the block that it starts has no `=>` of
/// its own, so it holds no arms of a `match` in the header, and it ends on a line where another
/// `{` or a comparison follows it, so the body comes later. Reports it, so that the block is read as the one
/// after the call, and the body after it as the body (GRM-13).
pub(super) fn at_block_in_header(p: &mut Parser<'_>) -> bool {
    let is_header = p.braces() == Braces::Forbidden;
    if !is_header || !p.at(SyntaxKind::LBrace) || p.spacing(0) == Spacing::NewLine {
        return false;
    }
    let mut depth = 0_usize;
    let mut ahead = 0_usize;
    let is_mistake = loop {
        let kind = p.nth(ahead);
        if kind == SyntaxKind::EndOfFile || (kind == SyntaxKind::FatArrow && depth == 1) {
            break false;
        }
        if kind == SyntaxKind::LBrace {
            depth += 1;
        } else if kind == SyntaxKind::RBrace && depth > 1 {
            depth -= 1;
        } else if kind == SyntaxKind::RBrace {
            let next = ahead + 1;
            break AFTER_BLOCK.contains(p.nth(next)) && p.spacing(next) != Spacing::NewLine;
        }
        ahead += 1;
    };
    if is_mistake {
        p.error(
            SpecRule::GRM_13,
            "a block after a call cannot be in the header of `if`, `match`, `for`, `while`, or \
             `handle`, because the first `{` after it starts their body; put the call in \
             parentheses, as in `match (f(a) { ... }) {`, or give its value a name with `let` \
             first",
        );
    }
    is_mistake
}

/// Reads `(a, b)` after `value`, and a block after it. Also says where a further block would be.
pub(super) fn call(p: &mut Parser<'_>, value: Value) -> (Value, Tail) {
    let call = value.node.precede(p);
    let arguments = atoms::arguments(p, atoms::Placeholders::Forbidden);
    let mut tail = Tail::Value;
    if at_block_in_header(p) {
        tail = Tail::Block;
        block(p);
    } else if at_block(p) {
        tail = Tail::Block;
        match arguments {
            Arguments::None => p.error(
                SpecRule::EXP_50,
                "leave out `()` before a block that is the only argument",
            ),
            // The block is the argument of the last parameter, also after arguments with names.
            Arguments::Some => {}
        }
        block(p);
    }
    let value = expressions::other(call.complete(p, SyntaxKind::CallExpr));
    (value, tail)
}

/// Reads `assert a == b`, where the parentheses are missing, as the call that was meant. `start` is
/// the first token of the name.
pub(super) fn call_without_parentheses(p: &mut Parser<'_>, value: Value, start: usize) -> Value {
    let call = value.node.precede(p);
    if p.report_foreign_word(start) {
        // The cases after `switch x` are skipped as well.
        p.in_header(expressions::any_expr);
        if p.at(SyntaxKind::LBrace) {
            p.skip_block();
        }
        return expressions::other(call.complete(p, SyntaxKind::Error));
    }
    let first = p.position();
    let arguments = p.start();
    let mut commas = Commas::Written;
    loop {
        let argument = p.start();
        expressions::expr(p);
        argument.complete(p, SyntaxKind::Arg);
        if !p.eat(SyntaxKind::Comma) {
            if !p.at_next_bare_argument() {
                break;
            }
            commas = Commas::Missing;
        }
    }
    arguments.complete(p, SyntaxKind::ArgList);
    p.report_bare_call(start, first, commas);
    expressions::other(call.complete(p, SyntaxKind::CallExpr))
}

/// Reads `{ ... }` after `div`.
pub(super) fn call_with_block(p: &mut Parser<'_>, value: Value) -> Value {
    let call = value.node.precede(p);
    block(p);
    expressions::other(call.complete(p, SyntaxKind::CallExpr))
}

/// Reads the block after a call. Fields instead of statements most likely belong to a record whose
/// name was written in lower case.
fn block(p: &mut Parser<'_>) {
    let block = p.start();
    let starts_with_field = p.nth(1) == SyntaxKind::LowerIdent
        && matches!(p.nth(2), SyntaxKind::Colon | SyntaxKind::Comma);
    if starts_with_field {
        p.error(
            SpecRule::EXP_50,
            "a block after a call holds statements, not fields; a record starts with the name of \
             its type, as in `Point { x: 1 }`",
        );
        records::fields(p);
    } else if p.nth(1) == SyntaxKind::DotDot {
        p.error(
            SpecRule::EXP_50,
            "a block after a call holds statements; a record as an argument goes in parentheses, \
             as in `f({ ..order, total: 5 })`",
        );
        records::block_or_update(p);
    } else {
        statements::block(p);
    }
    block.complete(p, SyntaxKind::BlockArg);
}

/// What the last part of an expression is, which says whether a block can follow it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tail {
    /// `div`, `html.div`, or `items.first().each`: a block after it calls the function.
    Name,
    /// A block after a call: `f { a }`, after which no other block can follow.
    Block,
    /// A stage of a pipeline: `x |> f(a)`.
    Stage,
    /// Anything else, such as `items[0]`.
    Value,
}

/// Reports a block that cannot be passed to a call, and reads it, so that its content does not
/// cause more errors.
pub(super) fn misplaced_block(p: &mut Parser<'_>, tail: Tail) {
    let message = match tail {
        Tail::Block => "only one block can follow a call",
        Tail::Stage => {
            "a stage of a pipeline cannot have a block after it; call the function without `|>`"
        }
        Tail::Name | Tail::Value => "a block can follow only a call or the name of a function",
    };
    p.error(SpecRule::GRM_23, message);
    let error = p.start();
    statements::block(p);
    error.complete(p, SyntaxKind::Error);
}

/// Reads each `|> f(a)` after `value`, with the `?` after it (GRM-16).
pub(super) fn stages(p: &mut Parser<'_>, mut value: Value) -> Value {
    while p.continues_with(SyntaxKind::PipeGt) {
        let pipe = value.node.precede(p);
        p.bump();
        stage(p);
        value = expressions::other(pipe.complete(p, SyntaxKind::PipeExpr));
        while p.eat_on_line(SyntaxKind::Question) {
            let question = value.node.precede(p);
            value = expressions::other(question.complete(p, SyntaxKind::QuestionExpr));
        }
    }
    value
}

/// Reads `Queue.push(_, item)` after `|>`.
fn stage(p: &mut Parser<'_>) {
    const NAME: TokenSet = TokenSet::new(&[SyntaxKind::LowerIdent, SyntaxKind::UpperIdent]);
    let is_name = |p: &Parser<'_>| {
        p.at_any(NAME) || p.at(SyntaxKind::SelfTypeKw) || p.current().is_keyword_token()
    };
    if !is_name(p) {
        return p.error(
            SpecRule::GRM_21,
            "a pipeline continues with the name of a function",
        );
    }
    let stage = p.start();
    stage_name(p);
    while p.at(SyntaxKind::Dot) && is_name_at(p, 1) {
        p.bump();
        stage_name(p);
    }
    if p.continues_with(SyntaxKind::LParen) {
        atoms::arguments(p, atoms::Placeholders::Allowed);
    }
    stage.complete(p, SyntaxKind::Stage);
    if at_block(p) {
        misplaced_block(p, Tail::Stage);
    }
}

/// Whether the token `ahead` places ahead is a name, including a keyword used as one.
fn is_name_at(p: &Parser<'_>, ahead: usize) -> bool {
    let kind = p.nth(ahead);
    matches!(kind, SyntaxKind::LowerIdent | SyntaxKind::UpperIdent)
        || kind.is_keyword_token() && kind != SyntaxKind::SelfTypeKw
}

/// Reads a name in a stage, with a keyword as that name for recovery.
fn stage_name(p: &mut Parser<'_>) {
    if p.at(SyntaxKind::SelfTypeKw) {
        p.bump();
    } else if p.current().is_keyword_token() {
        let case = p.recovered_case().unwrap_or(NameCase::Lower);
        p.keyword_name(case);
    } else {
        p.bump();
    }
}
