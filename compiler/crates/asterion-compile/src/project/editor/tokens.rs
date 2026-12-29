//! Names in the text of a file, and what they are a part of.

use asterion_span::{FileId, Span, TextRange, TextSize};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::files::File;
use crate::project::places;

/// The part of a declaration of this kind that is called `name`.
pub(super) fn member_of(
    file: FileId,
    declared: &SyntaxNode,
    kind: SyntaxKind,
    name: &str,
) -> Option<Span> {
    let parts = declared.descendants().filter(|node| node.kind() == kind);
    let mut names = parts.filter_map(|part| places::name_token(&part));
    let found = names.find(|token| token.text() == name)?;
    Some(Span {
        file,
        range: found.text_range(),
    })
}

/// The start of the file of a module, which stands for the module.
pub(super) fn module_place(file: FileId) -> Span {
    Span {
        file,
        range: TextRange::empty(TextSize::default()),
    }
}

/// The name at exactly `range`.
pub(crate) fn token_at(file: &File, range: TextRange) -> Option<SyntaxToken> {
    let root = file.syntax().syntax();
    let token = root.token_at_offset(range.start()).right_biased()?;
    (token.text_range() == range && is_identifier(&token)).then_some(token)
}

/// The parts of the path of an import, such as `domain` and `order`.
pub(crate) fn path_of(import: &ast::Import) -> Vec<SyntaxToken> {
    let names = import.path().enumerate();
    let is_after_slash = |token: &SyntaxToken| {
        code_before(token).is_some_and(|before| before.kind() == SyntaxKind::Slash)
    };
    let path = names.take_while(|(position, token)| *position == 0 || is_after_slash(token));
    path.map(|(_, token)| token).collect()
}

/// The name after `as` in an import.
pub(crate) fn alias_of(import: &ast::Import) -> Option<SyntaxToken> {
    // The word `as` is a name everywhere else, and stands after the path.
    import.path().nth(path_of(import).len() + 1)
}

/// The token before `token` that is no comment or space.
pub(super) fn code_before(token: &SyntaxToken) -> Option<SyntaxToken> {
    let mut before = token.prev_token();
    while let Some(found) = before {
        if !found.kind().is_trivia() {
            return Some(found);
        }
        before = found.prev_token();
    }
    None
}

/// The record that a name creates, as `Circle` or `Shape.Circle` before `{`.
pub(super) fn record_of(name: &SyntaxNode) -> Option<SyntaxNode> {
    let parent = name.parent()?;
    (parent.kind() == SyntaxKind::RecordExpr).then_some(parent)
}

/// Whether a name says what a declaration does: a clause for an operation, or the trait or a
/// function of an implementation.
pub(super) fn implements(token: &SyntaxToken, parent: &SyntaxNode) -> bool {
    if let Some(clause) = ast::Clause::cast(parent.clone()) {
        return clause.operation().as_ref() == Some(token);
    }
    if parent.kind() == SyntaxKind::Fn {
        let around = parent.ancestors().nth(2);
        return around.is_some_and(|around| around.kind() == SyntaxKind::Impl);
    }
    let implementation = parent.parent().and_then(ast::Impl::cast);
    let name = implementation.and_then(|implementation| implementation.trait_name());
    name.is_some_and(|name| name.syntax() == parent)
}

/// Where the type parameter that a name stands for is declared.
pub(super) fn type_parameter(token: &SyntaxToken) -> Option<SyntaxToken> {
    if token.kind() != SyntaxKind::UpperIdent {
        return None;
    }
    let mut lists = token
        .parent_ancestors()
        .flat_map(|node| node.children().filter_map(ast::GenericParams::cast));
    lists.find_map(|list| {
        let mut names = list.params().filter_map(|parameter| parameter.name());
        names.find(|name| name.text() == token.text())
    })
}

pub(crate) fn is_identifier(token: &SyntaxToken) -> bool {
    matches!(
        token.kind(),
        SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
    )
}

/// The names in a part of a file, in the order of the text.
pub(crate) fn identifiers(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    asterion_syntax::descendant_tokens(node).filter(is_identifier)
}

/// The path of an import, and the names after its `with`.
pub(crate) fn path_and_names(import: &ast::Import) -> (String, Vec<String>) {
    let text = |token: SyntaxToken| token.text().to_owned();
    let path: Vec<_> = path_of(import).into_iter().map(text).collect();
    let names = import.names().into_iter().flat_map(|list| list.names());
    let names = names.filter_map(|name| name.lower().or_else(|| name.upper()));
    (path.join("/"), names.map(text).collect())
}
