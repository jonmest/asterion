//! Expressions with operators (section 5).

use asterion_spec::SpecRule;

use super::calls::{self, End, Tail};
use super::{atoms, patterns, records, statements, types};
use crate::SyntaxKind;
use crate::kind::TokenSet;
use crate::parser::{Braces, Completed, Context, NameCase, Parser};

/// A finished expression.
#[derive(Debug, Clone, Copy)]
pub(super) struct Value {
    pub(super) node: Completed,
    pub(super) shape: Shape,
}

/// What an expression looks like, as far as it matters for what can follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    /// `order` or `order.item`: a variable with fields, or a module.
    Name,
    /// `grid[0]`: can be assigned, but is not a module.
    Place,
    /// `Order`: a type or variant.
    TypeName,
    /// `order.Status`: a type of a module, which a variant can follow.
    TypeOfModule,
    /// `Event.Placed` or `order.Event.Placed`.
    QualifiedTypeName,
    Other,
}

/// Where `return` without a value ends.
const RETURN_END: TokenSet = TokenSet::new(&[
    SyntaxKind::RBrace,
    SyntaxKind::RParen,
    SyntaxKind::RBracket,
    SyntaxKind::InterpolationEnd,
    SyntaxKind::Comma,
    SyntaxKind::Semicolon,
    SyntaxKind::EndOfFile,
]);

/// What extends as far right as possible and is therefore no operand (GRM-12).
const GREEDY: TokenSet = TokenSet::new(&[
    SyntaxKind::ReturnKw,
    SyntaxKind::BreakKw,
    SyntaxKind::ContinueKw,
]);

/// Whether operators of one level can follow each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chain {
    Yes,
    No,
}

/// Binary operators from loosest to tightest (GRM-11). Pipelines come before all of them.
const LEVELS: &[(TokenSet, Chain)] = &[
    (TokenSet::new(&[SyntaxKind::PipePipe]), Chain::Yes),
    (TokenSet::new(&[SyntaxKind::AmpAmp]), Chain::Yes),
    (
        TokenSet::new(&[
            SyntaxKind::EqEq,
            SyntaxKind::BangEq,
            SyntaxKind::Lt,
            SyntaxKind::LtEq,
            SyntaxKind::Gt,
            SyntaxKind::GtEq,
        ]),
        Chain::No,
    ),
    (
        TokenSet::new(&[SyntaxKind::DotDot, SyntaxKind::DotDotEq]),
        Chain::No,
    ),
    (
        TokenSet::new(&[SyntaxKind::Plus, SyntaxKind::Minus]),
        Chain::Yes,
    ),
    (
        TokenSet::new(&[SyntaxKind::Star, SyntaxKind::Slash, SyntaxKind::Percent]),
        Chain::Yes,
    ),
];

/// How many of the levels bind tighter than the operators for bits, where other languages have them.
const ARITHMETIC: usize = 2;

/// Reads an expression, or reports that there is none.
pub(super) fn expr(p: &mut Parser<'_>) -> Option<Value> {
    p.nested(|p| {
        if p.at_recovered_keyword() {
            return pipeline(p);
        }
        if p.at_closure() {
            return Some(closure(p));
        }
        if p.at(SyntaxKind::Pipe)
            && let Some(closure) = atoms::foreign_closure(p)
        {
            return Some(other(closure));
        }
        let jump = p.start();
        if p.eat(SyntaxKind::ReturnKw) {
            value_of_jump(p);
            return Some(other(jump.complete(p, SyntaxKind::ReturnExpr)));
        }
        if p.at_stop() {
            p.bump_as(SyntaxKind::StopKw);
            value_of_jump(p);
            return Some(other(jump.complete(p, SyntaxKind::StopExpr)));
        }
        if p.eat(SyntaxKind::BreakKw) {
            return Some(other(jump.complete(p, SyntaxKind::BreakExpr)));
        }
        if p.eat(SyntaxKind::ContinueKw) {
            return Some(other(jump.complete(p, SyntaxKind::ContinueExpr)));
        }
        pipeline(p)
    })
}

/// Reads the value of a `return` or a `stop`, if there is one.
fn value_of_jump(p: &mut Parser<'_>) {
    if !p.at_any(RETURN_END) && !p.at_new_statement() {
        expr(p);
    }
}

/// Like [`expr`], where the value itself does not matter.
pub(super) fn any_expr(p: &mut Parser<'_>) {
    expr(p);
}

pub(super) fn other(node: Completed) -> Value {
    Value {
        node,
        shape: Shape::Other,
    }
}

fn closure(p: &mut Parser<'_>) -> Value {
    let closure = p.start();
    p.bump();
    let params = p.start();
    p.bump();
    p.list(SyntaxKind::RParen, |p| {
        let param = p.start();
        patterns::pattern(p);
        if p.at(SyntaxKind::Colon) {
            types::annotation(p);
        }
        param.complete(p, SyntaxKind::ClosureParam);
    });
    params.complete(p, SyntaxKind::ClosureParamList);
    if p.eat(SyntaxKind::Arrow) {
        types::ty(p);
        types::optional_row(p, types::Effects::Listed);
        if p.at(SyntaxKind::LBrace) {
            statements::block(p);
        } else {
            p.error(
                SpecRule::GRM_21,
                "a closure with a written result type needs a block in braces, as in `fn(x: T) -> R { ... }`",
            );
            let body = p.start();
            statements::body(p);
            body.complete(p, SyntaxKind::Block);
        }
    } else {
        if p.at(SyntaxKind::FatArrow) {
            p.error(
                SpecRule::GRM_21,
                "the code of a closure follows its parameters without `=>`, as in `fn(n) n * 2`",
            );
            p.skip_token();
        }
        statements::body(p);
    }
    other(closure.complete(p, SyntaxKind::ClosureExpr))
}

fn pipeline(p: &mut Parser<'_>) -> Option<Value> {
    let start = p.position();
    let value = binary(p, LEVELS)?;
    if !p.continues_with(SyntaxKind::PipeGt) {
        return Some(value);
    }
    let (value, end) = calls::stages(p, value, start);
    let pipeline = p.part_from(start);
    let value = after_stages(p, value);
    if end == End::Stage {
        p.report_operator_after_stages(pipeline);
    }
    Some(value)
}

/// Reads `x |> f == y` as `(x |> f) == y`: a pipeline comes after all operators (GRM-11), so that
/// this one could not belong to anything else.
fn after_stages(p: &mut Parser<'_>, mut value: Value) -> Value {
    while !p.at_next_condition()
        && let Some(level) = LEVELS.iter().position(|(level, _)| p.at_operator(*level))
    {
        let tighter = LEVELS.get(level + 1..).unwrap_or_default();
        let binary_expr = value.node.precede(p);
        p.bump_operator();
        let start = p.position();
        let right = operand(p, tighter);
        if let Some(right) = right.filter(|_| p.continues_with(SyntaxKind::PipeGt)) {
            calls::stages(p, right, start);
        }
        value = other(binary_expr.complete(p, SyntaxKind::BinaryExpr));
    }
    value
}

/// Reads operators of the given levels.
fn binary(p: &mut Parser<'_>, levels: &[(TokenSet, Chain)]) -> Option<Value> {
    let Some(((operators, chain), tighter)) = levels.split_first() else {
        return unary(p);
    };
    let start = p.position();
    let mut left = operand(p, tighter)?;
    let mut count = 0_usize;
    while p.at_operator(*operators) && !p.at_next_condition() {
        if p.at_step() {
            let error = left.node.precede(p);
            p.skip_step(start);
            return Some(other(error.complete(p, SyntaxKind::Error)));
        }
        if let Some(message) = p.wrong_assignment() {
            p.error(SpecRule::GRM_21, message);
            let error = left.node.precede(p);
            p.bump();
            p.bump();
            expr(p);
            return Some(other(error.complete(p, SyntaxKind::Error)));
        }
        count += 1;
        if *chain == Chain::No && count > 1 {
            let operator = p.current_text();
            let message = if matches!(p.current(), SyntaxKind::DotDot | SyntaxKind::DotDotEq) {
                format!("a range has only two ends, so `{operator}` cannot be written twice")
            } else {
                format!("comparisons cannot be chained: write `a {operator} b && b {operator} c`")
            };
            p.error(SpecRule::GRM_11, message);
        }
        let binary_expr = left.node.precede(p);
        let is_range = p.at(SyntaxKind::DotDot);
        p.bump_operator();
        if is_range {
            p.skip_third_dot();
        }
        operand(p, tighter);
        left = other(binary_expr.complete(p, SyntaxKind::BinaryExpr));
    }
    Some(left)
}

/// Reads what is beside an operator of the level before `levels`.
fn operand(p: &mut Parser<'_>, levels: &[(TokenSet, Chain)]) -> Option<Value> {
    if levels.len() == ARITHMETIC {
        bits(p, levels, 0)
    } else {
        binary(p, levels)
    }
}

/// Reads operators for bits that are at least as tight as `weakest`, and reports them (TYP-48).
fn bits(p: &mut Parser<'_>, levels: &[(TokenSet, Chain)], weakest: u8) -> Option<Value> {
    let start = p.position();
    let mut left = binary(p, levels)?;
    while let Some(written) = p.bit_operator() {
        let strength = written.operator.strength;
        if strength < weakest {
            break;
        }
        let error = left.node.precede(p);
        p.bump_bit_operator(written);
        if written.assigns {
            expr(p);
        } else {
            bits(p, levels, strength + 1);
        }
        p.report_bit_operator(written, start);
        left = other(error.complete(p, SyntaxKind::Error));
    }
    Some(left)
}

fn unary(p: &mut Parser<'_>) -> Option<Value> {
    if p.at_bit_not() {
        return p.nested(|p| Some(bit_not(p)));
    }
    p.skip_reference();
    let kind = if p.at(SyntaxKind::Minus) || p.at(SyntaxKind::Bang) || p.at_not() {
        SyntaxKind::UnaryExpr
    } else if p.at_try() {
        SyntaxKind::Error
    } else {
        let value = postfix(p);
        p.skip_cast();
        return value;
    };
    p.nested(|p| {
        let unary_expr = p.start();
        if kind == SyntaxKind::Error {
            p.skip_try();
            unary(p);
            p.skip_catch();
        } else {
            p.bump_prefix();
            unary(p);
        }
        Some(other(unary_expr.complete(p, kind)))
    })
}

/// Reads `~value`, and reports it (TYP-48).
fn bit_not(p: &mut Parser<'_>) -> Value {
    let start = p.position();
    let error = p.start();
    p.bump();
    unary(p);
    p.report_bit_not(start);
    other(error.complete(p, SyntaxKind::Error))
}

fn postfix(p: &mut Parser<'_>) -> Option<Value> {
    if !p.at_recovered_keyword() && (p.at_any(GREEDY) || p.at_closure()) {
        let what = p.current().description();
        p.error(
            SpecRule::GRM_12,
            format!("put parentheses around code that starts with {what}"),
        );
        let wrapper = p.start();
        expr(p);
        return Some(other(wrapper.complete(p, SyntaxKind::Error)));
    }
    p.skip_prefix_word();
    let start = p.position();
    let value = atoms::atom(p)?;
    Some(rest_of_postfix(p, value, start))
}

/// Reads fields, calls, and all else that follows `value`, which begins at the token `start`.
pub(super) fn rest_of_postfix(p: &mut Parser<'_>, mut value: Value, start: usize) -> Value {
    let mut tail = if value.shape == Shape::Name {
        Tail::Name
    } else {
        Tail::Value
    };
    loop {
        value = read_sign(p, value);
        let last = tail;
        tail = Tail::Value;
        value = if p.at(SyntaxKind::Dot) {
            if p.nth(1) == SyntaxKind::LowerIdent {
                tail = Tail::Name;
            }
            field(p, value)
        } else if p.continues_with(SyntaxKind::LParen) {
            let (call, after) = calls::call(p, value);
            tail = after;
            call
        } else if p.continues_with(SyntaxKind::LBracket) {
            index(p, value)
        } else if last == Tail::Name && p.report_tag_after_dot() {
            let error = value.node.precede(p);
            atoms::string(p);
            other(error.complete(p, SyntaxKind::Error))
        } else if p.at_choice() {
            return choice(p, value);
        } else if p.eat_on_line(SyntaxKind::Question) {
            other(value.node.precede(p).complete(p, SyntaxKind::QuestionExpr))
        } else if p.continues_with(SyntaxKind::LBrace) && creates_record(p, value.shape) {
            let record = value.node.precede(p);
            records::fields(p);
            other(record.complete(p, SyntaxKind::RecordExpr))
        } else if last == Tail::Name && (calls::at_block(p) || calls::at_block_in_header(p)) {
            tail = Tail::Block;
            calls::call_with_block(p, value)
        } else {
            if calls::at_block(p) {
                calls::misplaced_block(p, last);
            } else if value.shape == Shape::Name && p.at_bare_arguments(start) {
                return calls::call_without_parentheses(p, value, start);
            }
            return value;
        };
    }
}

/// Reads `? a : b`, which is an error, after the condition.
fn choice(p: &mut Parser<'_>, condition: Value) -> Value {
    let error = condition.node.precede(p);
    p.skip_choice();
    expr(p);
    if p.eat(SyntaxKind::Colon) {
        expr(p);
    }
    other(error.complete(p, SyntaxKind::Error))
}

/// Reads `::` and the name after it, or the `!` of a macro, with the array in `vec![1, 2]`.
fn read_sign(p: &mut Parser<'_>, value: Value) -> Value {
    if p.at_double_colon() {
        p.skip_double_colon();
        return field(p, value);
    }
    if value.shape != Shape::Name || !p.at_macro() {
        return value;
    }
    let is_array = p.nth(1) == SyntaxKind::LBracket;
    p.skip_macro();
    if !is_array {
        return value;
    }
    let error = value.node.precede(p);
    atoms::atom(p);
    other(error.complete(p, SyntaxKind::Error))
}

fn creates_record(p: &mut Parser<'_>, shape: Shape) -> bool {
    let is_type = matches!(
        shape,
        Shape::TypeName | Shape::TypeOfModule | Shape::QualifiedTypeName
    );
    is_type && (p.braces() == Braces::Allowed || p.report_record_in_header())
}

fn field(p: &mut Parser<'_>, value: Value) -> Value {
    let field = value.node.precede(p);
    p.bump();
    let keyword_field =
        p.current().is_keyword_token() && !p.at(SyntaxKind::SelfTypeKw) && !p.at_new_statement();
    let shape = if keyword_field {
        let case = p.recovered_case().unwrap_or(NameCase::Lower);
        p.keyword_name(case);
        match value.shape {
            Shape::Name | Shape::Place => value.shape,
            Shape::TypeName | Shape::TypeOfModule | Shape::QualifiedTypeName | Shape::Other => {
                Shape::Other
            }
        }
    } else if p.eat(SyntaxKind::LowerIdent) {
        match value.shape {
            Shape::Name | Shape::Place => value.shape,
            Shape::TypeName | Shape::TypeOfModule | Shape::QualifiedTypeName | Shape::Other => {
                Shape::Other
            }
        }
    } else if p.eat(SyntaxKind::UpperIdent) {
        match value.shape {
            Shape::Name => Shape::TypeOfModule,
            Shape::TypeName | Shape::TypeOfModule => Shape::QualifiedTypeName,
            Shape::Place | Shape::QualifiedTypeName | Shape::Other => Shape::Other,
        }
    } else if p.eat(SyntaxKind::Integer) {
        match value.shape {
            Shape::Name | Shape::Place => Shape::Place,
            Shape::TypeName | Shape::TypeOfModule | Shape::QualifiedTypeName | Shape::Other => {
                Shape::Other
            }
        }
    } else {
        p.expected("the name of a field or function");
        Shape::Other
    };
    Value {
        node: field.complete(p, SyntaxKind::FieldExpr),
        shape,
    }
}

fn index(p: &mut Parser<'_>, value: Value) -> Value {
    let index = value.node.precede(p);
    p.bump();
    p.within(Context::BRACKETS, any_expr);
    p.expect_anywhere(SyntaxKind::RBracket);
    let is_place = matches!(value.shape, Shape::Name | Shape::Place);
    Value {
        node: index.complete(p, SyntaxKind::IndexExpr),
        shape: if is_place { Shape::Place } else { Shape::Other },
    }
}
