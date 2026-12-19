//! What to write for a type that is missing, when the code next to it shows the type (TYP-16).

use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::modules::names::Primitive;

/// The types that a value can be written with, as text. Two for a list such as `[1, 2]`.
pub(crate) fn of_value(value: &ast::Expr) -> Vec<String> {
    if let ast::Expr::ArrayExpr(array) = value {
        let element = (array.rest().is_none()).then(|| elements(array)).flatten();
        let Some(element) = element else {
            return Vec::new();
        };
        return vec![format!("Array[{element}]"), format!("List[{element}]")];
    }
    plain(value, &[]).into_iter().collect()
}

/// The type that `function` gives back, when its body shows it without a doubt.
pub(crate) fn of_result(function: &ast::Fn) -> Option<String> {
    let body = function.body()?;
    if has_names_of_its_own(body.syntax()) {
        return None;
    }
    let params = function.params()?;
    let params: Vec<(String, String)> = params
        .params()
        .filter_map(|param| {
            let name = param.name()?.text().to_owned();
            let ty = param.annotation()?.syntax().text().to_string();
            // `local T` and `fn(A) -> B` cannot simply be copied into a result.
            (!ty.contains(' ')).then_some((name, ty))
        })
        .collect();
    tail(&body, &params)
}

/// Whether the code makes names, so that a name in it can mean more than a parameter.
fn has_names_of_its_own(body: &SyntaxNode) -> bool {
    const BINDERS: [SyntaxKind; 5] = [
        SyntaxKind::LetKw,
        SyntaxKind::ForKw,
        SyntaxKind::FnKw,
        SyntaxKind::FatArrow,
        SyntaxKind::WhileKw,
    ];
    let mut tokens = asterion_syntax::descendant_tokens(body);
    tokens.any(|token| BINDERS.contains(&token.kind()))
}

fn elements(array: &ast::ArrayExpr) -> Option<String> {
    let mut types = array.elements().map(|element| plain(&element, &[]));
    let first = types.next()??;
    for next in types {
        if next.as_ref() != Some(&first) {
            return None;
        }
    }
    Some(first)
}

/// The type of the last expression of a block.
fn tail(block: &ast::Block, params: &[(String, String)]) -> Option<String> {
    let last = block.statements().last()?;
    let ast::Statement::ExprStmt(statement) = last else {
        return None;
    };
    let ends_here = statement.syntax().text().to_string();
    if ends_here.trim_end().ends_with(';') {
        return None;
    }
    plain(&statement.value()?, params)
}

/// The type of a value that does not depend on anything but its parts.
fn plain(value: &ast::Expr, params: &[(String, String)]) -> Option<String> {
    if let ast::Expr::Literal(literal) = value {
        return literal_type(literal);
    }
    if let ast::Expr::StringLit(_) = value {
        return Some("String".to_owned());
    }
    if let ast::Expr::ParenExpr(inner) = value {
        return plain(&inner.inner()?, params);
    }
    if let ast::Expr::NameExpr(name) = value {
        let text = name.syntax().text().to_string();
        let found = params.iter().find(|(known, _)| *known == text);
        return found.map(|(_, ty)| ty.clone());
    }
    if let ast::Expr::Block(block) = value {
        return tail(block, params);
    }
    if let ast::Expr::IfExpr(branches) = value
        && branches.let_condition().is_none()
    {
        let then = tail(&branches.then_block()?, params)?;
        let other = tail(&branches.else_block()?, params)?;
        return (then == other).then_some(then);
    }
    None
}

fn literal_type(literal: &ast::Literal) -> Option<String> {
    let mut tokens = asterion_syntax::child_tokens(literal.syntax())
        .filter(|token| !token.kind().is_trivia() && token.kind() != SyntaxKind::Minus);
    let token = tokens.next()?;
    let text = token.text();
    let suffix = || {
        let start = text.find(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E')?;
        let suffix = text.get(start..)?;
        Primitive::named(suffix).map(|_| suffix.to_owned())
    };
    let kind = token.kind();
    if kind == SyntaxKind::Integer {
        return Some(suffix().unwrap_or_else(|| "i32".to_owned()));
    }
    if kind == SyntaxKind::Float {
        return Some(suffix().unwrap_or_else(|| "f64".to_owned()));
    }
    if kind == SyntaxKind::Char {
        return Some("Char".to_owned());
    }
    (kind == SyntaxKind::TrueKw || kind == SyntaxKind::FalseKw).then(|| "Bool".to_owned())
}
