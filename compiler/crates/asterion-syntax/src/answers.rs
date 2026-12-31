//! `resume(value)` at the end of a clause, written with the value alone (EFF-14).

use rowan::TextRange;

use crate::ast::{self, AstNode};
use crate::{SyntaxNode, descendant_tokens};

/// What the `resume` of a clause gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answers {
    /// A value, for an operation that cannot fail.
    Values,
    /// A `Result`, for one that can.
    Results,
}

/// A change of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rewritten {
    /// The place.
    pub range: TextRange,
    /// What is there instead.
    pub text: String,
}

fn change(range: TextRange, text: &str) -> Rewritten {
    Rewritten {
        range,
        text: text.to_owned(),
    }
}

/// What to write in place of `resume(value)` where a clause ends with it. If the operation can fail, the
/// value is a `Result`: `Ok(a)` becomes `a`, `Err(b)` becomes `Fail.raise(b)`, and anything else gets a `?`.
/// `None` if this is no call with one argument.
#[must_use]
pub fn without_resume(call: &ast::CallExpr, answers: Answers) -> Option<Vec<Rewritten>> {
    let mut arguments = call.arguments()?.arguments();
    let (Some(argument), None) = (arguments.next(), arguments.next()) else {
        return None;
    };
    let value = argument.value()?;
    let mut changes = around(call.syntax(), value.syntax());
    if answers == Answers::Results {
        changes.extend(answer(&value));
    }
    changes.sort_by_key(|change| (change.range.start(), change.range.end()));
    Some(changes)
}

/// Takes away what `whole` has around `part`.
fn around(whole: &SyntaxNode, part: &SyntaxNode) -> Vec<Rewritten> {
    let (Some(whole), Some(part)) = (code_range(whole), code_range(part)) else {
        return Vec::new();
    };
    vec![
        change(TextRange::new(whole.start(), part.start()), ""),
        change(TextRange::new(part.end(), whole.end()), ""),
    ]
}

/// The changes that make the value of a function with a failure out of a `Result`.
fn answer(result: &ast::Expr) -> Vec<Rewritten> {
    let ends = last_values(result);
    if !matches!(&ends[..], [only] if only.syntax() == result.syntax()) {
        return ends.iter().flat_map(answer).collect();
    }
    if let ast::Expr::CallExpr(call) = result
        && let Some(changes) = answer_of_call(call)
    {
        return changes;
    }
    let Some(range) = code_range(result.syntax()) else {
        return Vec::new();
    };
    let is_one = matches!(
        result,
        ast::Expr::NameExpr(_)
            | ast::Expr::ParenExpr(_)
            | ast::Expr::FieldExpr(_)
            | ast::Expr::CallExpr(_)
            | ast::Expr::IndexExpr(_)
            | ast::Expr::QuestionExpr(_)
    );
    let end = TextRange::empty(range.end());
    if is_one {
        return vec![change(end, "?")];
    }
    let start = TextRange::empty(range.start());
    vec![change(start, "("), change(end, ")?")]
}

/// The same for a call that says itself whether it fails. `None` for any other.
fn answer_of_call(call: &ast::CallExpr) -> Option<Vec<Rewritten>> {
    let function = call.function()?;
    let name = function.syntax().text().to_string();
    let argument = call.arguments().and_then(|all| all.arguments().next());
    let argument = argument.and_then(|argument| argument.value());
    match name.trim() {
        "Ok" => Some(around(call.syntax(), argument?.syntax())),
        "Err" => {
            argument?;
            let name = code_range(function.syntax())?;
            Some(vec![change(name, "Fail.raise")])
        }
        "attempt" if argument.is_none() => {
            let body = call.block()?.body()?;
            Some(around(call.syntax(), body.syntax()))
        }
        "panic" | "todo" => Some(Vec::new()),
        _ => None,
    }
}

/// The expressions that can be the value of `expr`: those at the ends of its blocks and branches, or the
/// expression itself.
#[must_use]
pub fn last_values(expr: &ast::Expr) -> Vec<ast::Expr> {
    let of_block = |block: Option<ast::Block>| {
        let block = block.map(ast::Expr::Block);
        block.as_ref().map(last_values).unwrap_or_default()
    };
    if let ast::Expr::Block(block) = expr
        && let Some(ast::Statement::ExprStmt(last)) = block.statements().last()
    {
        return last.value().as_ref().map(last_values).unwrap_or_default();
    }
    if let ast::Expr::IfExpr(whole) = expr {
        let mut ends = of_block(whole.then_block());
        ends.extend(of_block(whole.else_block()));
        if let Some(other) = whole.else_if() {
            ends.extend(last_values(&ast::Expr::IfExpr(other)));
        }
        return ends;
    }
    if let ast::Expr::MatchExpr(whole) = expr {
        let arms = whole.arms().into_iter().flat_map(|arms| arms.arms());
        let values = arms.filter_map(|arm| arm.body());
        return values.flat_map(|value| last_values(&value)).collect();
    }
    vec![expr.clone()]
}

/// Where the code of a node is, without spaces and comments around it.
#[must_use]
pub fn code_range(node: &SyntaxNode) -> Option<TextRange> {
    let mut tokens = descendant_tokens(node).filter(|token| !token.kind().is_trivia());
    let first = tokens.next()?;
    let last = tokens.last().unwrap_or_else(|| first.clone());
    Some(TextRange::new(
        first.text_range().start(),
        last.text_range().end(),
    ))
}
