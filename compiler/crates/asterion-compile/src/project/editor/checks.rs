//! Whether something next to a declaration has a name already. What the new name would change in
//! the rest of the code is found by compiling the program with it, not here.

use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::compilation::Compilation;
use crate::project::editor::rename::{Declared, NameKind};
use crate::project::editor::tokens;
use crate::project::places;

/// Whether another part of the same thing, or another name of the module or the code around the
/// declaration, is called `name`.
pub(super) fn is_taken(compilation: &Compilation, declared: &Declared, name: &str) -> bool {
    let Some(kept) = &compilation.index.kept else {
        return false;
    };
    let file = declared.place.file;
    if declared.kind == NameKind::Module {
        return is_module(compilation, declared, name);
    }
    let mut files = kept.files.iter().zip(&kept.scopes);
    let Some((file, scope)) = files.find(|(found, _)| found.id == file) else {
        return false;
    };
    let Some(token) = tokens::token_at(file, declared.place.range) else {
        return false;
    };
    match declared.kind {
        NameKind::Field => in_group(
            &token,
            &[SyntaxKind::Variant, SyntaxKind::TypeDecl],
            SyntaxKind::Field,
            name,
        ),
        NameKind::Variant => in_group(&token, &[SyntaxKind::TypeDecl], SyntaxKind::Variant, name),
        NameKind::Operation | NameKind::TraitMember => {
            let around = [SyntaxKind::Effect, SyntaxKind::Trait, SyntaxKind::Impl];
            in_group(&token, &around, SyntaxKind::Fn, name)
        }
        NameKind::Parameter => {
            in_group(&token, &[SyntaxKind::Fn], SyntaxKind::Param, name)
                || is_variable_there(&token, name)
        }
        NameKind::TypeParameter => is_type_parameter_there(&token, name),
        NameKind::Variable => is_variable_there(&token, name),
        NameKind::Function
        | NameKind::ForeignFunction
        | NameKind::Type
        | NameKind::Effect
        | NameKind::Trait
        | NameKind::ImportAlias
        | NameKind::Value
        | NameKind::Module => {
            let mut symbols = scope.names().iter();
            symbols.any(|symbol| kept.symbols.text(*symbol) == name)
        }
    }
}

/// Whether the package has a module called `name` next to this one.
fn is_module(compilation: &Compilation, declared: &Declared, name: &str) -> bool {
    let kept = compilation.index.kept.as_ref();
    let files = || kept.into_iter().flat_map(|kept| &kept.files);
    let Some(file) = files().find(|file| file.id == declared.place.file) else {
        return false;
    };
    let folder = file.module.rsplit_once('/').map(|(folder, _)| folder);
    let new = folder.map_or_else(|| name.to_owned(), |folder| format!("{folder}/{name}"));
    files().any(|other| other.package == file.package && other.module == new)
}

/// Whether the nearest node of one of the kinds `around` has another part of the kind `part` that
/// is called `name`.
fn in_group(token: &SyntaxToken, around: &[SyntaxKind], part: SyntaxKind, name: &str) -> bool {
    let mut parents = token.parent_ancestors();
    let Some(group) = parents.find(|node| around.contains(&node.kind())) else {
        return false;
    };
    let parts = group.descendants().filter(|node| node.kind() == part);
    let mut others = parts.filter_map(|part| places::name_token(&part));
    others.any(|other| other.text() == name && other != *token)
}

fn is_type_parameter_there(token: &SyntaxToken, name: &str) -> bool {
    let around = token.parent_ancestors().filter_map(ast::Item::cast);
    let mut parts = around.flat_map(|item| item.syntax().descendants());
    parts.any(|node| {
        let parameter = ast::GenericParam::cast(node).and_then(|parameter| parameter.name());
        parameter.is_some_and(|other| other.text() == name && other != *token)
    })
}

/// Whether the code that can use the variable `token`, or the code around that, has another
/// variable called `name`.
fn is_variable_there(token: &SyntaxToken, name: &str) -> bool {
    let Some(scope) = scope_of(token) else {
        return false;
    };
    let Some(root) = token.parent_ancestors().last() else {
        return false;
    };
    let mut names = root.descendants().filter_map(|node| variable(&node));
    names.any(|other| {
        other.text() == name
            && other != *token
            && scope_of(&other).is_some_and(|its| {
                let (its, own) = (its.text_range(), scope.text_range());
                its.contains_range(own) || own.contains_range(its)
            })
    })
}

/// The block, arm, closure, loop, or function whose code can use a variable.
pub(crate) fn scope_of(token: &SyntaxToken) -> Option<SyntaxNode> {
    token.parent_ancestors().find(|node| {
        matches!(
            node.kind(),
            SyntaxKind::Block
                | SyntaxKind::MatchArm
                | SyntaxKind::ClosureExpr
                | SyntaxKind::ForExpr
                | SyntaxKind::WhileExpr
                | SyntaxKind::IfExpr
                | SyntaxKind::Clause
                | SyntaxKind::ReturnClause
                | SyntaxKind::Fn
                | SyntaxKind::Test
        )
    })
}

/// The name of the variable that a node declares.
fn variable(node: &SyntaxNode) -> Option<SyntaxToken> {
    if let Some(field) = ast::RecordPatField::cast(node.clone()) {
        return field.name().filter(|_| field.pattern().is_none());
    }
    let declares = matches!(
        node.kind(),
        SyntaxKind::BindPat | SyntaxKind::RestPat | SyntaxKind::Param
    );
    declares.then(|| places::name_token(node)).flatten()
}
