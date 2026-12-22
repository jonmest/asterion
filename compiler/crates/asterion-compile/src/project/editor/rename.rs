//! Where a name is used, and how to change it, for rename in an editor.

use asterion_span::{FileId, TextRange, TextSize};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::compilation::Compilation;
use crate::files::File;
use crate::project::completion::Kept;

use super::checks;
use super::uses;

/// What a name that can be renamed is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameKind {
    /// A function.
    Function,
    /// A type, record, or sum type.
    Type,
    /// A variant of a sum type.
    Variant,
    /// A field of a record or variant.
    Field,
    /// An effect.
    Effect,
    /// An operation of an effect.
    Operation,
    /// A trait.
    Trait,
    /// A function of a trait or an implementation.
    TraitMember,
    /// A parameter or `let` variable.
    Variable,
    /// A type parameter.
    TypeParameter,
    /// The name after `as` in an import.
    ImportAlias,
    /// A top-level `let`.
    Value,
}

/// A name that can be renamed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameTarget {
    /// The name as it is written now.
    pub name: String,
    /// Where the name is declared.
    pub range: TextRange,
    /// The file that holds the declaration.
    pub file: FileId,
    /// What kind of name it is.
    pub kind: RenameKind,
}

/// One change of a rename: replace the text at `range` with `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameEdit {
    /// The file to change.
    pub file: FileId,
    /// The range to replace.
    pub range: TextRange,
    /// The new text.
    pub text: String,
}

/// All changes of a rename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenamePlan {
    /// The name that was renamed.
    pub target: RenameTarget,
    /// Every change to make.
    pub edits: Vec<RenameEdit>,
}

/// Why a name cannot be renamed or a new name cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameProblem {
    /// There is no name at the place.
    NoName,
    /// The name cannot be renamed.
    Unsupported,
    /// The new name does not fit the kind of name.
    InvalidName(RenameKind),
    /// The new name already exists in the same scope.
    Taken(String),
    /// The new name would hide another name.
    Hidden(String),
}

/// A change that a rename makes in one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) file: FileId,
    pub(crate) range: TextRange,
    pub(crate) text: String,
}

impl Compilation {
    /// The name at a place that can be renamed, if there is one.
    #[must_use]
    pub fn rename_target(&self, file: FileId, offset: TextSize) -> Option<RenameTarget> {
        let source = self.files[file].text();
        let token = identifier_at(source, offset)?;
        if let Some(target) = syntax_target(file, &token) {
            return Some(target);
        }
        if let Some(target) = type_parameter_target(self, file, &token) {
            return Some(target);
        }
        let spot = self.index.at(file, offset)?;
        let place = spot.referred.as_ref()?.place?;
        let target_source = self.files[place.file].text();
        let target_token = token_at_range(target_source, place.range)?;
        let kind = kind_of_token(&target_token)?;
        Some(RenameTarget {
            name: target_token.text().to_owned(),
            range: target_token.text_range(),
            file: place.file,
            kind,
        })
    }

    /// Every change that gives the name at a place the text `new_name`.
    ///
    /// # Errors
    /// If there is no name, or the new name is not valid or would be hidden.
    pub fn rename(
        &self,
        file: FileId,
        offset: TextSize,
        new_name: &str,
    ) -> Result<RenamePlan, RenameProblem> {
        let Some(target) = self.rename_target(file, offset) else {
            return Err(RenameProblem::NoName);
        };
        if !is_valid_name(new_name, target.kind) {
            return Err(RenameProblem::InvalidName(target.kind));
        }
        let Some(kept) = &self.index.kept else {
            return Err(RenameProblem::Unsupported);
        };
        check_name(self, kept, &target, new_name)?;
        let edits = uses::occurrences(self, kept, &target, new_name)
            .into_iter()
            .map(|found| RenameEdit {
                file: found.file,
                range: found.range,
                text: found.text,
            })
            .collect();
        Ok(RenamePlan { target, edits })
    }
}

pub(super) fn identifier_at(source: &str, offset: TextSize) -> Option<SyntaxToken> {
    let parsed = asterion_syntax::parse(source);
    let is_name = |token: &SyntaxToken| {
        matches!(
            token.kind(),
            SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
        )
    };
    let offset_text = parsed.syntax().token_at_offset(offset);
    let left = offset_text.clone().left_biased().filter(is_name);
    left.or_else(|| offset_text.right_biased().filter(is_name))
}

fn token_at_range(source: &str, range: TextRange) -> Option<SyntaxToken> {
    let parsed = asterion_syntax::parse(source);
    let token = parsed
        .syntax()
        .token_at_offset(range.start())
        .right_biased()?;
    (token.text_range() == range).then_some(token)
}

/// A name that is written as its own declaration or pattern, without a spot to find it.
fn syntax_target(file: FileId, token: &SyntaxToken) -> Option<RenameTarget> {
    if token.kind() == SyntaxKind::LowerIdent && is_import_alias(token) {
        return Some(target(file, token, RenameKind::ImportAlias));
    }
    let parent = token.parent()?;
    let kind = parent.kind();
    let found = if kind == SyntaxKind::GenericParam {
        Some(RenameKind::TypeParameter)
    } else if matches!(
        kind,
        SyntaxKind::BindPat | SyntaxKind::Param | SyntaxKind::RestPat
    ) {
        Some(RenameKind::Variable)
    } else if kind == SyntaxKind::RecordPatField {
        record_pat_kind(&parent, token)
    } else if kind == SyntaxKind::RecordExprField {
        record_expr_kind(&parent, token)
    } else if kind == SyntaxKind::Field {
        Some(RenameKind::Field)
    } else if kind == SyntaxKind::Variant {
        Some(RenameKind::Variant)
    } else if kind == SyntaxKind::TypeDecl {
        Some(RenameKind::Type)
    } else if kind == SyntaxKind::Trait {
        Some(RenameKind::Trait)
    } else if kind == SyntaxKind::Effect {
        Some(RenameKind::Effect)
    } else if kind == SyntaxKind::Const {
        Some(RenameKind::Value)
    } else if kind == SyntaxKind::Fn {
        Some(function_kind(&parent))
    } else {
        None
    }?;
    Some(target(file, token, found))
}

fn record_pat_kind(parent: &SyntaxNode, token: &SyntaxToken) -> Option<RenameKind> {
    let field = ast::RecordPatField::cast(parent.clone())?;
    if field.name().as_ref() != Some(token) {
        return None;
    }
    if field.pattern().is_some() {
        Some(RenameKind::Field)
    } else {
        Some(RenameKind::Variable)
    }
}

fn record_expr_kind(parent: &SyntaxNode, token: &SyntaxToken) -> Option<RenameKind> {
    let field = ast::RecordExprField::cast(parent.clone())?;
    if field.name().as_ref() != Some(token) {
        return None;
    }
    field.value().is_some().then_some(RenameKind::Field)
}

fn target(file: FileId, token: &SyntaxToken, kind: RenameKind) -> RenameTarget {
    RenameTarget {
        name: token.text().to_owned(),
        range: token.text_range(),
        file,
        kind,
    }
}

fn is_import_alias(token: &SyntaxToken) -> bool {
    if token
        .parent()
        .is_none_or(|parent| parent.kind() != SyntaxKind::Import)
    {
        return false;
    }
    let mut before = token.prev_token();
    while let Some(found) = before {
        if !found.kind().is_trivia() {
            return found.kind() == SyntaxKind::LowerIdent && found.text() == "as";
        }
        before = found.prev_token();
    }
    false
}

fn function_kind(function: &SyntaxNode) -> RenameKind {
    let owner = function.ancestors().find(|node| {
        matches!(
            node.kind(),
            SyntaxKind::Effect | SyntaxKind::Trait | SyntaxKind::Impl
        )
    });
    match owner.map(|node| node.kind()) {
        Some(SyntaxKind::Effect) => RenameKind::Operation,
        Some(SyntaxKind::Trait | SyntaxKind::Impl) => RenameKind::TraitMember,
        _ => RenameKind::Function,
    }
}

/// A use of a type parameter, whose declaration is in the generic parameters around it.
fn type_parameter_target(
    compilation: &Compilation,
    file: FileId,
    token: &SyntaxToken,
) -> Option<RenameTarget> {
    if token.kind() != SyntaxKind::UpperIdent || !is_in_type_name(token) {
        return None;
    }
    let root = top_item(token)?;
    let name = token.text();
    let found = tokens_of(&root).find(|other| {
        other.kind() == SyntaxKind::UpperIdent
            && other.text() == name
            && other
                .parent()
                .is_some_and(|parent| parent.kind() == SyntaxKind::GenericParam)
    })?;
    let _ = compilation;
    Some(target(file, &found, RenameKind::TypeParameter))
}

fn is_in_type_name(token: &SyntaxToken) -> bool {
    token
        .parent_ancestors()
        .any(|node| node.kind() == SyntaxKind::TypeName)
}

fn top_item(token: &SyntaxToken) -> Option<SyntaxNode> {
    let file = token
        .parent_ancestors()
        .find(|node| node.kind() == SyntaxKind::SourceFile)?;
    let root = token
        .parent_ancestors()
        .find(|node| node.parent().as_ref() == Some(&file))?;
    Some(root)
}

pub(super) fn kind_of_token(token: &SyntaxToken) -> Option<RenameKind> {
    if token.kind() == SyntaxKind::LowerIdent && is_import_alias(token) {
        return Some(RenameKind::ImportAlias);
    }
    let parent = token.parent()?;
    let kind = parent.kind();
    if kind == SyntaxKind::GenericParam {
        Some(RenameKind::TypeParameter)
    } else if matches!(
        kind,
        SyntaxKind::BindPat | SyntaxKind::Param | SyntaxKind::RestPat
    ) {
        Some(RenameKind::Variable)
    } else if kind == SyntaxKind::RecordPatField {
        record_pat_kind(&parent, token)
    } else if kind == SyntaxKind::Field {
        Some(RenameKind::Field)
    } else if kind == SyntaxKind::Variant {
        Some(RenameKind::Variant)
    } else if kind == SyntaxKind::TypeDecl {
        Some(RenameKind::Type)
    } else if kind == SyntaxKind::Trait {
        Some(RenameKind::Trait)
    } else if kind == SyntaxKind::Effect {
        Some(RenameKind::Effect)
    } else if kind == SyntaxKind::Const {
        Some(RenameKind::Value)
    } else if kind == SyntaxKind::Fn {
        Some(function_kind(&parent))
    } else {
        None
    }
}

pub(super) fn tokens_of(node: &SyntaxNode) -> impl Iterator<Item = SyntaxToken> + use<> {
    asterion_syntax::descendant_tokens(node)
}

pub(super) fn kept_file(kept: &Kept, file: FileId) -> Option<&File> {
    kept.files.iter().find(|found| found.id == file)
}

use crate::project::places;

pub(super) fn declaration_range(file: &File, item: ItemId) -> Option<TextRange> {
    let declaration = file.declarations.iter().find(|found| found.id == item)?;
    let token = places::name_token(declaration.syntax.syntax())?;
    Some(declaration.written_at().unwrap_or(token.text_range()))
}

use asterion_span::ItemId;

pub(super) fn is_valid_name(name: &str, kind: RenameKind) -> bool {
    // In the clauses of a `handle`, `resume` is not a name (GRM-06).
    if name == "_" || name == "resume" || asterion_syntax::is_keyword(name) {
        return false;
    }
    let upper = matches!(
        kind,
        RenameKind::Type
            | RenameKind::Variant
            | RenameKind::Effect
            | RenameKind::Trait
            | RenameKind::TypeParameter
    );
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    let first_ok = if upper {
        first.is_ascii_uppercase()
    } else {
        first.is_ascii_lowercase() || first == '_'
    };
    first_ok && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn check_name(
    compilation: &Compilation,
    kept: &Kept,
    target: &RenameTarget,
    new_name: &str,
) -> Result<(), RenameProblem> {
    if new_name == target.name {
        return Ok(());
    }
    let Some(file) = kept_file(kept, target.file) else {
        return Ok(());
    };
    let source = uses::text(file);
    let Some(token) = token_at_range(&source, target.range) else {
        return Ok(());
    };
    let name_taken = checks::is_taken(compilation, kept, target, &token, new_name);
    if name_taken {
        return Err(RenameProblem::Taken(new_name.to_owned()));
    }
    if checks::would_hide(compilation, kept, target, new_name) {
        return Err(RenameProblem::Hidden(new_name.to_owned()));
    }
    Ok(())
}
