//! Calls, and the block that can follow them (EXP-50, GRM-23).

use asterion_spec::SpecRule;

use super::atoms::{self, Arguments};
use super::expressions::{self, Value};
use super::{records, statements};
use crate::SyntaxKind;
use crate::parser::{Braces, Parser, Spacing};

/// Whether a `{` here would be a block after a call: it is on the same line, and not the one that
/// starts the block of an `if` or a loop (GRM-13).
pub(super) fn at_block(p: &Parser<'_>) -> bool {
    p.at(SyntaxKind::LBrace) && p.spacing(0) != Spacing::NewLine && p.braces() == Braces::Allowed
}

/// Reads `(a, b)` after `value`, and a block after it. Also says where a further block would be.
pub(super) fn call(p: &mut Parser<'_>, value: Value) -> (Value, Tail) {
    let call = value.node.precede(p);
    let arguments = atoms::arguments(p, atoms::Placeholders::Forbidden);
    let mut tail = Tail::Value;
    if at_block(p) {
        tail = Tail::Block;
        match arguments {
            Arguments::None => p.error(
                SpecRule::EXP_50,
                "leave out `()` before a block that is the only argument",
            ),
            Arguments::Named => p.error(
                SpecRule::EXP_50,
                "a block after a call has no name, so it cannot follow an argument with one",
            ),
            Arguments::Positional => {}
        }
        block(p);
    }
    let value = expressions::other(call.complete(p, SyntaxKind::CallExpr));
    (value, tail)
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
