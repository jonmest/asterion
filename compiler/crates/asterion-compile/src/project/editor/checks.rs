//! Whether a new name is already taken, or would hide another name.

use asterion_span::{FileId, Span};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::compilation::Compilation;
use crate::project::completion::Kept;
use crate::project::editor::rename::{RenameKind, RenameTarget};
use crate::project::editor::uses;

pub(super) fn is_taken(
    compilation: &Compilation,
    kept: &Kept,
    target: &RenameTarget,
    token: &SyntaxToken,
    new_name: &str,
) -> bool {
    match target.kind {
        RenameKind::Field => fields_taken(token, new_name, target),
        RenameKind::Variant => variants_taken(token, new_name, target),
        RenameKind::Operation => operations_taken(token, new_name, target),
        RenameKind::TraitMember => members_taken(token, new_name, target),
        RenameKind::TypeParameter => generics_taken(token, new_name, target),
        RenameKind::Variable => locals_taken(token, new_name, target),
        RenameKind::ImportAlias
        | RenameKind::Function
        | RenameKind::Type
        | RenameKind::Trait
        | RenameKind::Effect
        | RenameKind::Value => scope_taken(compilation, kept, target, new_name),
    }
}

fn ancestor_owned(token: &SyntaxToken, kinds: &[SyntaxKind]) -> Option<SyntaxNode> {
    token
        .parent_ancestors()
        .find(|node| kinds.contains(&node.kind()))
}

fn names_of(node: &SyntaxNode, kind: SyntaxKind, new_name: &str, target: &RenameTarget) -> bool {
    node.descendants().any(|child| {
        child.kind() == kind
            && uses::ident_tokens(&child)
                .next()
                .is_some_and(|name| name.text() == new_name && name.text_range() != target.range)
    })
}

fn fields_taken(token: &SyntaxToken, new_name: &str, target: &RenameTarget) -> bool {
    let Some(owner) = ancestor_owned(token, &[SyntaxKind::Variant, SyntaxKind::TypeDecl]) else {
        return false;
    };
    names_of(&owner, SyntaxKind::Field, new_name, target)
}

fn variants_taken(token: &SyntaxToken, new_name: &str, target: &RenameTarget) -> bool {
    let Some(owner) = ancestor_owned(token, &[SyntaxKind::TypeDecl]) else {
        return false;
    };
    names_of(&owner, SyntaxKind::Variant, new_name, target)
}

fn operations_taken(token: &SyntaxToken, new_name: &str, target: &RenameTarget) -> bool {
    let Some(owner) = ancestor_owned(token, &[SyntaxKind::Effect]) else {
        return false;
    };
    names_of(&owner, SyntaxKind::Fn, new_name, target)
}

fn members_taken(token: &SyntaxToken, new_name: &str, target: &RenameTarget) -> bool {
    let Some(owner) = ancestor_owned(token, &[SyntaxKind::Trait, SyntaxKind::Impl]) else {
        return false;
    };
    names_of(&owner, SyntaxKind::Fn, new_name, target)
}

fn generics_taken(token: &SyntaxToken, new_name: &str, target: &RenameTarget) -> bool {
    for parent in token.parent_ancestors() {
        if matches!(
            parent.kind(),
            SyntaxKind::Fn
                | SyntaxKind::TypeDecl
                | SyntaxKind::Trait
                | SyntaxKind::Effect
                | SyntaxKind::Impl
                | SyntaxKind::Const
        ) {
            let found = parent
                .descendants()
                .filter(|node| node.kind() == SyntaxKind::GenericParam)
                .filter_map(|node| uses::ident_tokens(&node).next())
                .any(|name| name.text() == new_name && name.text_range() != target.range);
            if found {
                return true;
            }
        }
        if parent.kind() == SyntaxKind::SourceFile {
            break;
        }
    }
    false
}

fn locals_taken(token: &SyntaxToken, new_name: &str, target: &RenameTarget) -> bool {
    let Some(scope) = ancestor_owned(
        token,
        &[SyntaxKind::Fn, SyntaxKind::Test, SyntaxKind::Const],
    ) else {
        return false;
    };
    for node in scope.descendants() {
        let name = local_name(&node);
        if let Some(name) = name
            && name.text() == new_name
            && name.text_range() != target.range
        {
            return true;
        }
    }
    false
}

fn local_name(node: &SyntaxNode) -> Option<SyntaxToken> {
    let kind = node.kind();
    if matches!(
        kind,
        SyntaxKind::BindPat | SyntaxKind::RestPat | SyntaxKind::Param
    ) {
        return uses::ident_tokens(node).next();
    }
    if kind == SyntaxKind::RecordPatField {
        return ast::RecordPatField::cast(node.clone())
            .filter(|field| field.pattern().is_none())
            .and_then(|field| field.name());
    }
    None
}

fn scope_taken(
    compilation: &Compilation,
    kept: &Kept,
    target: &RenameTarget,
    new_name: &str,
) -> bool {
    if scope_has_name(kept, target.file, new_name) {
        return true;
    }
    let place = Span {
        file: target.file,
        range: target.range,
    };
    for file in &kept.files {
        if file.id == target.file {
            continue;
        }
        let referenced =
            compilation.index.spots(file.id).iter().any(|spot| {
                spot.referred.as_ref().and_then(|referred| referred.place) == Some(place)
            });
        if referenced && scope_has_name(kept, file.id, new_name) {
            return true;
        }
    }
    false
}

fn scope_has_name(kept: &Kept, file: FileId, name: &str) -> bool {
    let Some(position) = kept.files.iter().position(|found| found.id == file) else {
        return false;
    };
    kept.scopes.get(position).is_some_and(|scope| {
        scope
            .names()
            .iter()
            .any(|symbol| kept.symbols.text(*symbol) == name)
    })
}

pub(super) fn would_hide(
    compilation: &Compilation,
    kept: &Kept,
    target: &RenameTarget,
    new_name: &str,
) -> bool {
    if !matches!(
        target.kind,
        RenameKind::ImportAlias
            | RenameKind::Function
            | RenameKind::Type
            | RenameKind::Trait
            | RenameKind::Effect
            | RenameKind::Value
    ) {
        return false;
    }
    let place = Span {
        file: target.file,
        range: target.range,
    };
    for file in &kept.files {
        let spots: Vec<_> = compilation
            .index
            .spots(file.id)
            .iter()
            .filter(|spot| {
                spot.referred.as_ref().and_then(|referred| referred.place) == Some(place)
            })
            .map(|spot| spot.range)
            .collect();
        if spots.is_empty() {
            continue;
        }
        let parsed = uses::parse(file);
        for node in parsed.descendants() {
            let Some(name) = local_name(&node) else {
                continue;
            };
            if name.text() != new_name {
                continue;
            }
            let Some(scope) = node.ancestors().find(|parent| {
                matches!(
                    parent.kind(),
                    SyntaxKind::Fn | SyntaxKind::Test | SyntaxKind::Const
                )
            }) else {
                continue;
            };
            let range = scope.text_range();
            if spots
                .iter()
                .any(|spot| file.id != target.file && range.contains_range(*spot))
            {
                return true;
            }
        }
    }
    false
}
