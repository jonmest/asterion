//! What to write for a type that is missing, when the code next to it shows the type (TYP-16), and for a trait
//! that is none.

use asterion_diag::{ErrorReported, Report};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::lowering::Lowering;
use crate::modules::elsewhere::Missing;
use crate::modules::names::Primitive;

/// The types that a value can be written with, as text. Two for a list such as `[1, 2]`.
pub(super) fn of_value(value: &ast::Expr) -> Vec<String> {
    if let ast::Expr::ArrayExpr(array) = value {
        let element = (array.rest().is_none()).then(|| elements(array)).flatten();
        let Some(element) = element else {
            return Vec::new();
        };
        return vec![format!("Array[{element}]"), format!("List[{element}]")];
    }
    arithmetic(value)
        .or_else(|| plain(value, &[]))
        .into_iter()
        .collect()
}

const OPERATORS: [SyntaxKind; 5] = [
    SyntaxKind::Plus,
    SyntaxKind::Minus,
    SyntaxKind::Star,
    SyntaxKind::Slash,
    SyntaxKind::Percent,
];

/// The type of `60 * 60`: the operators are not looked at, so it is only said when both sides are
/// literals of one type.
fn arithmetic(value: &ast::Expr) -> Option<String> {
    let ast::Expr::BinaryExpr(binary) = value else {
        return None;
    };
    let mut tokens = asterion_syntax::child_tokens(binary.syntax());
    tokens.find(|token| OPERATORS.contains(&token.kind()))?;
    let side = |side: ast::Expr| arithmetic(&side).or_else(|| plain(&side, &[]));
    let left = side(binary.left()?)?;
    (side(binary.right()?)? == left).then_some(left)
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
    if let ast::Expr::UnaryExpr(unary) = value
        && let Some(ast::Expr::Literal(literal)) = unary.operand()
        && asterion_syntax::child_tokens(unary.syntax()).any(|t| t.kind() == SyntaxKind::Minus)
    {
        return literal_type(&literal).filter(|ty| ty != "Bool" && ty != "Char");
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

impl Lowering<'_> {
    /// Reports a name of something else where a trait is needed. A type can have the name that people
    /// know for a trait (MOD-32).
    // [TYP-20]
    pub(crate) fn no_trait(&mut self, name: &ast::TypeName) -> ErrorReported {
        let node = self.node(name.syntax().clone());
        let report = Report::new(SpecRule::TYP_20, self.place(node), "this is not a trait");
        let known = name.name().and_then(|token| {
            let symbol = self.symbol(&token);
            Missing::used(self.names.program, self.item.file, symbol).other_name()
        });
        self.diagnostics.error(match known {
            Some(advice) => advice.on(report),
            None => report,
        })
    }
}
