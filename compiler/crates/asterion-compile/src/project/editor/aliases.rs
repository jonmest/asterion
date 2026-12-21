//! Rename of type parameters and import aliases.

use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::project::editor::rename;
use crate::project::editor::uses::{self, Collect};

pub(super) fn type_parameter(collect: &mut Collect<'_>) {
    let Some(file) = rename::kept_file(collect.kept, collect.target.file) else {
        return;
    };
    let parsed = uses::parse(file);
    let Some(token) = uses::target_token(&parsed, collect.target.range) else {
        return;
    };
    let Some(scope) = token.parent_ancestors().find(|node| {
        matches!(
            node.kind(),
            SyntaxKind::Fn
                | SyntaxKind::TypeDecl
                | SyntaxKind::Trait
                | SyntaxKind::Effect
                | SyntaxKind::Impl
                | SyntaxKind::Const
        )
    }) else {
        return;
    };
    let old = collect.old();
    for node in scope.descendants() {
        if node.kind() == SyntaxKind::GenericParam {
            if let Some(name) = uses::ident_tokens(&node).find(|name| name.text() == old) {
                collect.add_name(collect.target.file, name.text_range());
            }
        } else if node.kind() == SyntaxKind::TypeName {
            for token in uses::ident_tokens(&node) {
                if token.text() == old {
                    collect.add_name(collect.target.file, token.text_range());
                }
            }
        }
    }
}

pub(super) fn import_alias(collect: &mut Collect<'_>) {
    let Some(file) = rename::kept_file(collect.kept, collect.target.file) else {
        return;
    };
    let parsed = uses::parse(file);
    collect.add_name(collect.target.file, collect.target.range);
    let old = collect.old();
    for token in uses::ident_tokens(&parsed) {
        if token.text() != old || token.text_range() == collect.target.range {
            continue;
        }
        let is_root = token
            .parent()
            .filter(|parent| parent.kind() == SyntaxKind::NameExpr)
            .and_then(|parent| parent.parent())
            .is_some_and(|parent| parent.kind() == SyntaxKind::FieldExpr);
        let is_type_module = token
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::TypeName)
            && next_code_token(&token).is_some_and(|next| next.kind() == SyntaxKind::Dot);
        if !is_root && !is_type_module {
            continue;
        }
        let shadowed = collect
            .compilation
            .index
            .at(collect.target.file, token.text_range().start())
            .is_some_and(|spot| spot.name.is_some() && spot.range == token.text_range());
        if !shadowed {
            collect.add_name(collect.target.file, token.text_range());
        }
    }
}

fn next_code_token(token: &SyntaxToken) -> Option<SyntaxToken> {
    let mut next = token.next_token();
    while let Some(found) = next {
        if !found.kind().is_trivia() {
            return Some(found);
        }
        next = found.next_token();
    }
    None
}
