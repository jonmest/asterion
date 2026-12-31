//! What imports say in the text: the path of the module, and the name that it gets.

use std::iter;

use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

/// The paths that a file imports, as [`Import::path`](crate::Import::path) has them, for whoever needs nothing else of it.
pub fn imported_paths(source: &ast::SourceFile) -> impl Iterator<Item = String> {
    source.imports().map(|import| {
        let parts = parts(&import, alias(&import).as_ref());
        joined(&parts)
    })
}

/// The names in the path of an import, without the one that it gives the module.
pub(crate) fn parts(import: &ast::Import, alias: Option<&SyntaxToken>) -> Vec<SyntaxToken> {
    let path = import.path();
    path.filter(|part| Some(part) != alias && !is_as(part, alias))
        .collect()
}

pub(crate) fn joined(parts: &[SyntaxToken]) -> String {
    let parts: Vec<_> = parts.iter().map(SyntaxToken::text).collect();
    parts.join("/")
}

/// The name after `as`. It is the only name in an import that follows another one directly.
pub(crate) fn alias(import: &ast::Import) -> Option<SyntaxToken> {
    let mut tokens =
        asterion_syntax::child_tokens(import.syntax()).filter(|token| !token.kind().is_trivia());
    let mut previous = SyntaxKind::Slash;
    let is_name = |kind| kind == SyntaxKind::LowerIdent;
    tokens.find(|token| {
        let follows_name = is_name(previous) && is_name(token.kind());
        previous = token.kind();
        follows_name
    })?;
    tokens.find(|token| is_name(token.kind()))
}

/// Whether `part` is the word `as` before `alias`.
fn is_as(part: &SyntaxToken, alias: Option<&SyntaxToken>) -> bool {
    let Some(alias) = alias else { return false };
    let mut before = iter::successors(alias.prev_token(), SyntaxToken::prev_token);
    before.find(|token| !token.kind().is_trivia()).as_ref() == Some(part)
}
