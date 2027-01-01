//! An operation that a clause for this operation uses. It looks like a call of itself, and is none.

use asterion_compile::asterion_syntax::ast::{self, AstNode};
use asterion_compile::asterion_syntax::{SyntaxNode, SyntaxToken, parse};
use asterion_span::TextSize;

/// What the editor says at such an operation.
// [EFF-12]
pub(crate) const MEANING: &str = "In the clause for this operation, it goes to the handler further out. The clause does not call itself.";

/// Whether the name at `offset` is an operation in its own clause.
pub(crate) fn is_at(source: &str, offset: TextSize) -> bool {
    let mut tokens = parse(source).syntax().token_at_offset(offset);
    tokens.any(|token| is_in_own_clause(&token) == Some(true))
}

fn is_in_own_clause(token: &SyntaxToken) -> Option<bool> {
    let field = token.parent_ancestors().find_map(ast::FieldExpr::cast)?;
    let written = plain(field.syntax());
    let mut inside = field.syntax().clone();
    for node in field.syntax().ancestors().skip(1) {
        if let Some(clause) = ast::Clause::cast(node.clone()) {
            let is_code = clause.body().is_some_and(|body| body.syntax() == &inside);
            return Some(is_code && name_of(&clause)? == written);
        }
        if let Some(handle) = ast::HandleExpr::cast(node.clone())
            && let Some(clauses) = handle.clauses()
        {
            // The code of another `handle` in the clause, which has clauses for it as well.
            let mut clauses = clauses.syntax().children().filter_map(ast::Clause::cast);
            if clauses.any(|clause| name_of(&clause).as_ref() == Some(&written)) {
                return Some(false);
            }
        }
        inside = node;
    }
    None
}

/// `Store.load` for `Store[i32].load(id) => ...`
fn name_of(clause: &ast::Clause) -> Option<String> {
    let effect = clause.effect()?.name()?;
    let effect = plain(effect.syntax());
    let effect = effect.split('[').next()?;
    Some(format!("{effect}.{}", clause.operation()?.text()))
}

fn plain(node: &SyntaxNode) -> String {
    let text = node.text().to_string();
    text.split_whitespace().collect()
}
