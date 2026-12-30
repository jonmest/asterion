//! Whether a place is one for the name of a trait after `deriving`.

use asterion_compile::asterion_syntax::ast::{self, AstNode};
use asterion_compile::asterion_syntax::{SyntaxKind, parse};
use asterion_span::TextSize;

/// Whether the name of a trait in the `deriving` of a type is written at `offset`, and not what stands
/// in the parentheses after one. Those of an effect are others.
pub(super) fn is_derived(source: &str, offset: usize) -> bool {
    let root = parse(source).syntax();
    let Ok(at) = TextSize::try_from(offset) else {
        return false;
    };
    let token = root.token_at_offset(at).left_biased();
    let parent = token.and_then(|token| token.parent());
    // A name that is there, or the place for the next one.
    let clause = parent.and_then(|parent| {
        if parent.kind() == SyntaxKind::TypeName {
            parent.parent()?.parent()
        } else {
            Some(parent)
        }
    });
    let clause = clause.and_then(ast::DerivingClause::cast);
    let around = clause.and_then(|clause| clause.syntax().parent());
    around.is_some_and(|around| around.kind() == SyntaxKind::TypeDecl)
}
