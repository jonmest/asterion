//! `resume(value)` at the end of a clause, written with the value alone (EFF-14).

use rowan::TextRange;

use crate::ast::{self, AstNode};
use crate::{SyntaxNode, descendant_tokens};

/// A place, and what stands there instead.
type Change = (TextRange, String);

/// What to write in place of `resume(value)` where a clause ends with it. If the operation can fail, the
/// value is a `Result`: `Ok(a)` becomes `a`, `Err(b)` becomes `Fail.raise(b)`, and anything else gets a `?`.
/// `None` if this is no call with one argument.
#[must_use]
pub fn without_resume(call: &ast::CallExpr, can_fail: bool) -> Option<Vec<Change>> {
    let mut arguments = call.arguments()?.arguments();
    let (Some(argument), None) = (arguments.next(), arguments.next()) else {
        return None;
    };
    let value = argument.value()?;
    let mut changes = around(call.syntax(), value.syntax());
    if can_fail {
        changes.extend(answer(&value));
    }
    changes.sort_by_key(|(range, _)| (range.start(), range.end()));
    Some(changes)
}

/// Takes away what `whole` has around `part`.
fn around(whole: &SyntaxNode, part: &SyntaxNode) -> Vec<Change> {
    let (Some(whole), Some(part)) = (code_range(whole), code_range(part)) else {
        return Vec::new();
    };
    vec![
        (TextRange::new(whole.start(), part.start()), String::new()),
        (TextRange::new(part.end(), whole.end()), String::new()),
    ]
}

/// The changes that make the value of a function with a failure out of a `Result`.
fn answer(result: &ast::Expr) -> Vec<Change> {
    let ends = last_values(result);
    if !matches!(&ends[..], [only] if only.syntax() == result.syntax()) {
        return ends.iter().flat_map(answer).collect();
    }
    if let ast::Expr::CallExpr(call) = result {
        let function = call.function();
        let name = function
            .as_ref()
            .map(|name| name.syntax().text().to_string());
        let argument = call.arguments().and_then(|all| all.arguments().next());
        let argument = argument.and_then(|argument| argument.value());
        match (name.as_deref().map(str::trim), argument, call.block()) {
            (Some("Ok"), Some(value), _) => return around(call.syntax(), value.syntax()),
            (Some("Err"), Some(_), _) => {
                let name = function.and_then(|name| code_range(name.syntax()));
                return name
                    .map(|name| (name, "Fail.raise".to_owned()))
                    .into_iter()
                    .collect();
            }
            (Some("attempt"), None, Some(block)) => {
                let body = block.body();
                return body.map_or_else(Vec::new, |body| around(call.syntax(), body.syntax()));
            }
            (Some("panic" | "todo"), ..) => return Vec::new(),
            _ => {}
        }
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
        return vec![(end, "?".to_owned())];
    }
    let start = TextRange::empty(range.start());
    vec![(start, "(".to_owned()), (end, ")?".to_owned())]
}

/// The expressions that can be the value of `expr`: those at the ends of its blocks and branches, or the
/// expression itself.
#[must_use]
pub fn last_values(expr: &ast::Expr) -> Vec<ast::Expr> {
    let of_block = |block: Option<ast::Block>| {
        let block = block.map(ast::Expr::Block);
        block.as_ref().map(last_values).unwrap_or_default()
    };
    match expr {
        ast::Expr::Block(block) => match block.statements().last() {
            Some(ast::Statement::ExprStmt(last)) => {
                last.value().as_ref().map(last_values).unwrap_or_default()
            }
            _ => vec![expr.clone()],
        },
        ast::Expr::IfExpr(whole) => {
            let mut ends = of_block(whole.then_block());
            ends.extend(of_block(whole.else_block()));
            if let Some(other) = whole.else_if() {
                ends.extend(last_values(&ast::Expr::IfExpr(other)));
            }
            ends
        }
        ast::Expr::MatchExpr(whole) => {
            let arms = whole.arms().into_iter().flat_map(|arms| arms.arms());
            let values = arms.filter_map(|arm| arm.body());
            values.flat_map(|value| last_values(&value)).collect()
        }
        _ => vec![expr.clone()],
    }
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
