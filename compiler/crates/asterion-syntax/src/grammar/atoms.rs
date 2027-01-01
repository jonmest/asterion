//! Expressions without operators (section 5, `primary`).

use asterion_spec::SpecRule;

use super::expressions::{Shape, Value};
use super::{control, expressions, patterns, records, statements, types};
use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::{Completed, Context, NO_VALUE, NameCase, Parser, Spacing};

type Atom = fn(&mut Parser<'_>) -> Completed;

const ATOMS: &[(SyntaxKind, Atom)] = &[
    (SyntaxKind::Integer, literal),
    (SyntaxKind::Float, literal),
    (SyntaxKind::Char, literal),
    (SyntaxKind::TrueKw, literal),
    (SyntaxKind::FalseKw, literal),
    (SyntaxKind::Quote, string),
    (SyntaxKind::RawQuote, string),
    (SyntaxKind::SelfKw, name),
    (SyntaxKind::Question, question),
    (SyntaxKind::Dot, named_field),
    (SyntaxKind::LParen, parentheses),
    (SyntaxKind::LBracket, array),
    (SyntaxKind::LBrace, records::block_or_update),
    (SyntaxKind::IfKw, control::if_expr),
    (SyntaxKind::MatchKw, control::match_expr),
    (SyntaxKind::ForKw, control::for_expr),
    (SyntaxKind::WhileKw, control::while_expr),
];

pub(super) fn atom(p: &mut Parser<'_>) -> Option<Value> {
    if let Some(case) = p.recovered_case() {
        let name = p.start();
        p.bump_as(case.token());
        let shape = match case {
            NameCase::Lower => Shape::Name,
            NameCase::Upper => Shape::TypeName,
        };
        return Some(Value {
            node: name.complete(p, SyntaxKind::NameExpr),
            shape,
        });
    }
    if p.at_declaration() {
        // Unfinished code before a declaration, whose first word could also be a name.
        p.expected("an expression");
        return None;
    }
    if p.at_handle() {
        return Some(expressions::other(control::handle_expr(p)));
    }
    if p.at_resume() {
        let resume = p.start();
        p.bump_as(SyntaxKind::ResumeKw);
        return Some(expressions::other(resume.complete(p, SyntaxKind::NameExpr)));
    }
    if p.at(SyntaxKind::LowerIdent) {
        return Some(name_or_template(p));
    }
    if p.at(SyntaxKind::UpperIdent) || p.at(SyntaxKind::SelfTypeKw) {
        return Some(Value {
            node: name(p),
            shape: Shape::TypeName,
        });
    }
    if let Some((_, parse)) = ATOMS.iter().find(|(start, _)| p.at(*start)) {
        return Some(expressions::other(parse(p)));
    }
    if p.at(SyntaxKind::Underscore) {
        p.report_gap_outside_call();
        let wildcard = p.start();
        p.bump();
        return Some(expressions::other(wildcard.complete(p, SyntaxKind::Error)));
    }
    p.expected("an expression");
    None
}

fn literal(p: &mut Parser<'_>) -> Completed {
    let literal = p.start();
    p.bump();
    literal.complete(p, SyntaxKind::Literal)
}

fn name(p: &mut Parser<'_>) -> Completed {
    let name = p.start();
    p.bump();
    name.complete(p, SyntaxKind::NameExpr)
}

/// Reads `total`, or `sql"..."` without a space (LEX-19).
fn name_or_template(p: &mut Parser<'_>) -> Value {
    let is_string = matches!(p.nth(1), SyntaxKind::Quote | SyntaxKind::RawQuote);
    if !is_string || p.spacing(1) != Spacing::Joined {
        return Value {
            node: name(p),
            shape: Shape::Name,
        };
    }
    let template = p.start();
    p.bump();
    string(p);
    expressions::other(template.complete(p, SyntaxKind::TemplateExpr))
}

/// The error for `"${share:.2}"`, which other languages have.
const NO_FORMAT: &str = "a value in a text has no format after a `:`; two decimal places are \
                         `${value.to_fixed(2)}`, and a width of 8 is \
                         `${value.display().pad_start(8, fill: ' ')}`";

/// The error for a `?` where an expression begins.
const NO_HOLE: &str = "`?` is written after a call that can fail; for code that is not written \
                       yet, write `todo()`, whose warning says which type is needed";

/// Reads a string. If its end is missing, the lexer has already said so.
pub(super) fn string(p: &mut Parser<'_>) -> Completed {
    string_with(p, |p| {
        if p.at(SyntaxKind::DotDot) {
            p.error(
                SpecRule::EXP_68,
                "`..` in the `${ }` of a text is only for a pattern",
            );
            p.bump();
        }
        p.within(Context::BLOCK, expressions::any_expr);
    })
}

/// Reads a string in which `inside` reads what is in each `${ }`.
pub(super) fn string_with(p: &mut Parser<'_>, inside: impl Fn(&mut Parser<'_>)) -> Completed {
    let string = p.start();
    let quote = p.current();
    p.bump();
    loop {
        if p.at(SyntaxKind::InterpolationStart) {
            let interpolation = p.start();
            p.bump();
            inside(p);
            if !p.eat(SyntaxKind::InterpolationEnd) {
                if p.at(SyntaxKind::Colon) {
                    p.error(SpecRule::GRM_21, NO_FORMAT);
                } else if !p.at_end() {
                    p.expected("`}`");
                }
                p.skip_until(TokenSet::new(&[]));
                p.eat(SyntaxKind::InterpolationEnd);
            }
            interpolation.complete(p, SyntaxKind::Interpolation);
        } else if !p.eat(SyntaxKind::StringText) {
            break;
        }
    }
    if p.at(quote) && p.spacing(0) == Spacing::Joined {
        p.bump();
    }
    string.complete(p, SyntaxKind::StringLit)
}

/// Reads a string without interpolation, where only a fixed text makes sense.
pub(super) fn expect_string(p: &mut Parser<'_>) {
    if !p.at(SyntaxKind::Quote) && !p.at(SyntaxKind::RawQuote) {
        return p.expected("a string");
    }
    if p.nth(1) == SyntaxKind::InterpolationStart || p.nth(2) == SyntaxKind::InterpolationStart {
        p.error(
            SpecRule::GRM_21,
            "this text cannot contain `${ }`: write it without values",
        );
    }
    string(p);
}

/// The error for `?price`, which other languages have for code that is not written yet.
fn question(p: &mut Parser<'_>) -> Completed {
    let hole = p.start();
    p.error(SpecRule::GRM_15, NO_HOLE);
    p.bump();
    if p.spacing(0) == Spacing::Joined {
        p.eat(SyntaxKind::LowerIdent);
    }
    hole.complete(p, SyntaxKind::Error)
}

/// Reads `.title` or `.pool.size`, which names a field of a record (EXP-67).
fn named_field(p: &mut Parser<'_>) -> Completed {
    let named = p.start();
    let mut upper = "a variant is written without the dot, as in `Paid`; after a dot, write a \
                     field, which starts with a lowercase letter, as in `.title`";
    loop {
        if let Some(message) = wrong_name(p.nth(1), upper) {
            p.error(SpecRule::EXP_67, message);
            p.bump();
            p.bump();
            return named.complete(p, SyntaxKind::Error);
        }
        upper = "the names of fields start with a lowercase letter";
        p.bump();
        let is_away = p.spacing(0) == Spacing::NewLine;
        if is_away || !p.keyword_name(NameCase::Lower) && !p.eat(SyntaxKind::LowerIdent) {
            p.expected("the name of a field");
            break;
        }
        if !p.at(SyntaxKind::Dot) {
            break;
        }
    }
    named.complete(p, SyntaxKind::NamedFieldExpr)
}

/// Why `after` cannot follow the dot of a field by its name, if it is something else that has a dot.
/// `upper` is what to say about an upper-case name.
fn wrong_name(after: SyntaxKind, upper: &'static str) -> Option<&'static str> {
    if after == SyntaxKind::UpperIdent {
        return Some(upper);
    }
    let is_number = matches!(after, SyntaxKind::Integer | SyntaxKind::Float);
    is_number.then_some(
        "a number starts with a digit, as in `0.5`, and a field with a letter, as in `.title`",
    )
}

/// `(a)` is grouping, and `()` and `(a, b)` are tuples (GRM-18).
pub(super) fn parentheses(p: &mut Parser<'_>) -> Completed {
    let parentheses = p.start();
    p.bump();
    let count = p.list(SyntaxKind::RParen, element);
    let kind = if count == 1 {
        SyntaxKind::ParenExpr
    } else {
        SyntaxKind::TupleExpr
    };
    parentheses.complete(p, kind)
}

fn array(p: &mut Parser<'_>) -> Completed {
    let array = p.start();
    p.bump();
    p.list(SyntaxKind::RBracket, element_or_rest);
    array.complete(p, SyntaxKind::ArrayExpr)
}

/// An expression, or `..rest` at the end.
fn element_or_rest(p: &mut Parser<'_>) {
    if !p.at(SyntaxKind::DotDot) {
        return element(p);
    }
    let rest = p.start();
    p.bump();
    p.skip_third_dot();
    element(p);
    rest.complete(p, SyntaxKind::RestExpr);
    patterns::expect_last(
        p,
        SyntaxKind::RBracket,
        "`..` has to come last in an array; to add an element at the end, write `items.push(item)`",
    );
}

/// An expression in a list or a condition, where an assignment is a likely mistake.
pub(super) fn element(p: &mut Parser<'_>) {
    if foreign_closure(p).is_some() {
        return;
    }
    let value = expressions::expr(p);
    if !statements::at_assignment(p) {
        return;
    }
    if p.at(SyntaxKind::Eq) {
        let message = "an assignment is a statement; use `==` to compare";
        p.error_meant(SpecRule::GRM_10, message.to_owned(), "==");
    } else {
        p.error(SpecRule::GRM_10, NO_VALUE);
    }
    if let Some(value) = value {
        // Read as the comparison that was meant.
        let comparison = value.node.precede(p);
        p.bump_as(SyntaxKind::EqEq);
        expressions::expr(p);
        comparison.complete(p, SyntaxKind::BinaryExpr);
    }
}

/// Reads `n => n * 2`, `(a, b) => a + b`, or `|n| n * 2`, which are closures in other languages, as
/// the closure that was meant (EXP-26).
pub(super) fn foreign_closure(p: &mut Parser<'_>) -> Option<Completed> {
    // How many tokens the parameters have, with what is around them.
    let count = if p.at(SyntaxKind::LowerIdent) {
        1
    } else {
        let close = if p.at(SyntaxKind::LParen) {
            SyntaxKind::RParen
        } else if p.at(SyntaxKind::Pipe) {
            SyntaxKind::Pipe
        } else {
            return None;
        };
        let mut end = 1;
        while matches!(
            p.nth(end),
            SyntaxKind::LowerIdent
                | SyntaxKind::UpperIdent
                | SyntaxKind::LBracket
                | SyntaxKind::RBracket
                | SyntaxKind::Colon
                | SyntaxKind::Comma
                | SyntaxKind::Underscore
        ) {
            end += 1;
        }
        if p.nth(end) != close {
            return None;
        }
        end + 1
    };
    let has_arrow = p.nth(count) == SyntaxKind::FatArrow;
    if !has_arrow && !p.at(SyntaxKind::Pipe) {
        return None;
    }
    p.error(
        SpecRule::GRM_21,
        "a function without a name is written with `fn`, as in `fn(n) n * 2`",
    );
    let closure = p.start();
    let parameters = p.start();
    let end = p.position() + count;
    while p.position() < end {
        if p.at(SyntaxKind::LowerIdent) || p.at(SyntaxKind::Underscore) {
            let parameter = p.start();
            patterns::pattern(p);
            if p.at(SyntaxKind::Colon) {
                types::annotation(p);
            }
            parameter.complete(p, SyntaxKind::ClosureParam);
        } else {
            p.bump();
        }
    }
    parameters.complete(p, SyntaxKind::ClosureParamList);
    if has_arrow {
        p.bump();
    }
    statements::body(p);
    Some(closure.complete(p, SyntaxKind::ClosureExpr))
}

/// Whether a call has arguments in its parentheses, as far as a block after them cares (EXP-50).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Arguments {
    None,
    Some,
}

pub(super) fn arguments(p: &mut Parser<'_>) -> Arguments {
    let arguments = p.start();
    p.bump();
    let mut last = Arguments::None;
    p.list(SyntaxKind::RParen, |p| {
        argument(p);
        last = Arguments::Some;
    });
    arguments.complete(p, SyntaxKind::ArgList);
    last
}

/// Reads `value`, `name: value`, `name:`, `_`, or `name: _` (EXP-11).
fn argument(p: &mut Parser<'_>) {
    let argument = p.start();
    let keyword_label = p.current().is_keyword_token() && p.nth(1) == SyntaxKind::Colon;
    let has_name = keyword_label
        || p.at(SyntaxKind::LowerIdent)
            && p.nth(1) == SyntaxKind::Colon
            && p.nth(2) != SyntaxKind::Colon;
    if keyword_label {
        p.keyword_name(NameCase::Lower);
        p.bump();
    } else if has_name {
        p.bump();
        p.bump();
    }
    let is_shorthand = has_name && (p.at(SyntaxKind::Comma) || p.at(SyntaxKind::RParen));
    // In `f(_ + 1)`, it does not stand for the whole argument, which is a mistake.
    let is_gap =
        p.at(SyntaxKind::Underscore) && matches!(p.nth(1), SyntaxKind::Comma | SyntaxKind::RParen);
    if is_gap {
        p.bump();
    } else if !is_shorthand {
        element(p);
    }
    argument.complete(p, SyntaxKind::Arg);
}
