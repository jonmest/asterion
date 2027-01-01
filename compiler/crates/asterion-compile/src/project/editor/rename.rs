//! Where a name is used, and what each of these places says after it is renamed. [`names`] finds
//! them.

use asterion_resolve::Visibility;
use asterion_span::{FileId, Span, TextRange, TextSize};
use asterion_syntax::ast::{AstNode, Item};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::compilation::Compilation;
use crate::library::Library;
use crate::project::completion::Asked;
use crate::project::editor::checks;
use crate::project::editor::names::{Finder, Form, Named};
use crate::project::editor::tokens;
use crate::project::places::{self, Referred};

/// What a name stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    /// A function.
    Function,
    /// A function in an `extern` block, which has its name in the foreign code as well.
    ForeignFunction,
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
    /// A parameter of a function, which its callers can name.
    Parameter,
    /// A `let` variable, or another variable in code.
    Variable,
    /// A type parameter.
    TypeParameter,
    /// The name after `as` in an import.
    ImportAlias,
    /// A top-level `let`.
    Value,
    /// A module, which has the name of its file.
    Module,
}

/// Which files can use a declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Audience {
    /// Only the one that has it.
    File,
    /// Those of its package.
    Package,
    /// Those of every package.
    Everywhere,
}

/// The declaration that a name stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// Its name as it is written now. For a module, the last part of its path.
    pub name: String,
    /// Where the name is, or the start of the file of a module.
    pub place: Span,
    /// The name that was asked about, which is in the file that was asked about.
    pub asked: TextRange,
    /// What it is.
    pub kind: NameKind,
    /// Who can use it.
    pub audience: Audience,
}

/// A place where a declaration is used, or where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Use {
    /// The file.
    pub file: FileId,
    /// Where the name is.
    pub range: TextRange,
    /// Where the declaration is.
    pub place: Span,
    /// Whether it says what the declaration does: a clause of `handle` for an operation, or an
    /// implementation of a trait or of its function.
    pub is_implementation: bool,
    form: Form,
}

/// An import of a module of the program or the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Imported {
    /// Where its path is, such as `domain/order`.
    pub range: TextRange,
    /// The file of the module.
    pub module: FileId,
    /// Whether it gives the module another name, with `as`.
    pub has_alias: bool,
}

/// Why a name cannot be renamed, or not to this name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameProblem {
    /// There is no name at the place.
    NoName,
    /// It is something that cannot be renamed, such as a built-in type.
    Unsupported,
    /// It is the name of a function in foreign code, which would not be found any more.
    Foreign(String),
    /// It is the name of a package, which `asterion.toml` says.
    Package(String),
    /// The new name does not fit what it is.
    InvalidName(NameKind),
    /// Something else has the new name already.
    Taken(String),
}

impl Compilation {
    /// The declaration that the name at a place stands for. Of the two in `Point { x }`, it is the
    /// variable.
    #[must_use]
    pub fn declared(&self, library: &Library, file: FileId, offset: TextSize) -> Option<Declared> {
        let asked = Asked::new(self, library, file)?;
        let named = Finder::new(&asked).at(offset).pop()?;
        let (name, kind, audience) = described(&asked, named.place)?;
        Some(Declared {
            name,
            place: named.place,
            asked: named.range,
            kind,
            audience,
        })
    }

    /// The declaration that the name at a place stands for as it is written, with its doc comment,
    /// and the place of the name.
    #[must_use]
    pub fn referred(
        &self,
        library: &Library,
        file: FileId,
        offset: TextSize,
    ) -> Option<(TextRange, Referred)> {
        let asked = Asked::new(self, library, file)?;
        let named = Finder::new(&asked).at(offset).pop()?;
        let mut referred = Referred {
            place: Some(named.place),
            ..Referred::default()
        };
        let declared = asked.file(named.place.file)?;
        if let Some(token) = tokens::token_at(declared, named.place.range)
            && let Some(node) = token.parent()
        {
            referred.header = places::header(&node);
            referred.doc = asterion_syntax::documentation(&node);
        } else if named.place.range.is_empty() {
            let path = asked.kept.modules.path_of(named.place.file)?;
            referred.header = format!("import {path}");
            referred.doc = asterion_syntax::documentation(declared.syntax().syntax());
        }
        Some((named.range, referred))
    }

    /// Every name in a file that stands for a declaration, with its own.
    #[must_use]
    pub fn uses_in(&self, library: &Library, file: FileId) -> Vec<Use> {
        let Some(asked) = Asked::new(self, library, file) else {
            return Vec::new();
        };
        let named = Finder::new(&asked).all().into_iter();
        named.map(|named| use_of(file, named)).collect()
    }

    /// The imports of a file that lead to a module.
    #[must_use]
    pub fn imports_in(&self, library: &Library, file: FileId) -> Vec<Imported> {
        let Some(asked) = Asked::new(self, library, file) else {
            return Vec::new();
        };
        let finder = Finder::new(&asked);
        let imports = asked.file(file).into_iter();
        let imports = imports.flat_map(|file| file.syntax().imports());
        let found = imports.filter_map(|import| {
            let path = tokens::path_of(&import);
            let (first, last) = (path.first()?, path.last()?);
            Some(Imported {
                range: first.text_range().cover(last.text_range()),
                module: finder.imported(&import)?,
                has_alias: tokens::alias_of(&import).is_some(),
            })
        });
        found.collect()
    }

    /// The path of the module in a file of the program or its packages, in its own package.
    #[must_use]
    pub fn source_module(&self, file: FileId) -> Option<&str> {
        let kept = self.index.kept.as_ref()?;
        let found = kept.files.iter().find(|found| found.id == file)?;
        Some(&found.module)
    }

    /// Whether `declared`, a declaration of this program, can be renamed to `new_name` as far as
    /// the names next to it are concerned.
    ///
    /// # Errors
    /// If it can never be renamed, if the new name is not a name of that kind, or if something
    /// there has it already.
    pub fn can_rename(&self, declared: &Declared, new_name: &str) -> Result<(), RenameProblem> {
        self.is_renamable(declared)?;
        if !is_valid_name(new_name, declared.kind) {
            return Err(RenameProblem::InvalidName(declared.kind));
        }
        if new_name != declared.name && checks::is_taken(self, declared, new_name) {
            return Err(RenameProblem::Taken(new_name.to_owned()));
        }
        Ok(())
    }

    /// Whether a declaration can be renamed at all.
    ///
    /// # Errors
    /// If something outside of the code has the name as well.
    pub fn is_renamable(&self, declared: &Declared) -> Result<(), RenameProblem> {
        if declared.kind == NameKind::ForeignFunction {
            return Err(RenameProblem::Foreign(declared.name.clone()));
        }
        if declared.kind == NameKind::Module && self.is_root(declared.place.file) {
            return Err(RenameProblem::Package(declared.name.clone()));
        }
        Ok(())
    }

    /// Whether a file is `lib`, which has the name of its package in imports.
    fn is_root(&self, file: FileId) -> bool {
        self.source_module(file) == Some("lib")
    }
}

impl Use {
    /// What the code at this place says after the declaration has the name `new_name`: the range
    /// to replace is that of the name.
    #[must_use]
    pub fn renamed(&self, old_name: &str, new_name: &str) -> String {
        match self.form {
            Form::Alone => new_name.to_owned(),
            Form::ShortField | Form::ShortParameter => format!("{new_name}: {old_name}"),
            Form::ShortVariable | Form::ShortArgument => format!("{old_name}: {new_name}"),
        }
    }

    /// Whether it is the second of two things that one name stands for: the variable in
    /// `Point { x }` or `move(to:)`.
    #[must_use]
    pub fn is_second(&self) -> bool {
        matches!(self.form, Form::ShortVariable | Form::ShortArgument)
    }

    /// Whether the name is followed by a colon without a value, as in `move(to:)`. The value is
    /// written after it when the name changes, so the colon goes away.
    #[must_use]
    pub fn takes_colon(&self) -> bool {
        matches!(self.form, Form::ShortParameter | Form::ShortArgument)
    }
}

fn use_of(file: FileId, named: Named) -> Use {
    Use {
        file,
        range: named.range,
        place: named.place,
        is_implementation: named.is_implementation,
        form: named.form,
    }
}

/// The name of the declaration at a place, what it is, and who can use it. `None` for something
/// without a name in a file, such as what `deriving` wrote.
fn described(asked: &Asked<'_>, place: Span) -> Option<(String, NameKind, Audience)> {
    if place.range.is_empty() {
        // The module `lib` has the name of its package elsewhere.
        let path = asked.kept.modules.path_of(place.file)?;
        let name = path.rsplit('/').next()?.to_owned();
        return Some((name, NameKind::Module, Audience::Everywhere));
    }
    let token = tokens::token_at(asked.file(place.file)?, place.range)?;
    let kind = kind_of(&token)?;
    let audience = match kind {
        NameKind::Variable | NameKind::TypeParameter | NameKind::ImportAlias => Audience::File,
        NameKind::Function
        | NameKind::ForeignFunction
        | NameKind::Type
        | NameKind::Variant
        | NameKind::Field
        | NameKind::Effect
        | NameKind::Operation
        | NameKind::Trait
        | NameKind::TraitMember
        | NameKind::Parameter
        | NameKind::Value
        | NameKind::Module => audience_of(asked, place.file, &token),
    };
    Some((token.text().to_owned(), kind, audience))
}

/// Who can use the declaration around a name, as its visibility and the indexes that pass it on say
/// (MOD-11, MOD-33).
fn audience_of(asked: &Asked<'_>, file: FileId, token: &SyntaxToken) -> Audience {
    let item = token.parent_ancestors().filter_map(Item::cast).last();
    // An implementation says nothing about it: its trait does, which can be anywhere.
    let Some(item) = item.filter(|item| !matches!(item, Item::Impl(_))) else {
        return Audience::Everywhere;
    };
    // A function in an `extern` block has its own visibility.
    let name = if let Item::Extern(_) = item {
        Some(token.clone())
    } else {
        places::name_token(item.syntax())
    };
    let symbol = name.and_then(|name| asked.kept.symbols.find(name.text()));
    let declared = symbol.and_then(|symbol| asked.tree(file).named(symbol));
    match declared.map(|declared| declared.audience(&asked.kept.modules)) {
        Some(Visibility::Private | Visibility::Package) => Audience::Package,
        Some(Visibility::Public) | None => Audience::Everywhere,
    }
}

/// What the declaration is whose name is `token`.
fn kind_of(token: &SyntaxToken) -> Option<NameKind> {
    let parent = token.parent()?;
    let kind = parent.kind();
    Some(if kind == SyntaxKind::Import {
        NameKind::ImportAlias
    } else if kind == SyntaxKind::Fn {
        function_kind(&parent)
    } else if kind == SyntaxKind::Param {
        NameKind::Parameter
    } else if matches!(
        kind,
        SyntaxKind::BindPat | SyntaxKind::RestPat | SyntaxKind::RecordPatField
    ) {
        NameKind::Variable
    } else if kind == SyntaxKind::GenericParam {
        NameKind::TypeParameter
    } else if kind == SyntaxKind::Field {
        NameKind::Field
    } else if kind == SyntaxKind::Variant {
        NameKind::Variant
    } else if kind == SyntaxKind::TypeDecl {
        NameKind::Type
    } else if kind == SyntaxKind::Trait {
        NameKind::Trait
    } else if kind == SyntaxKind::Effect {
        NameKind::Effect
    } else if kind == SyntaxKind::Const {
        NameKind::Value
    } else {
        return None;
    })
}

fn function_kind(function: &SyntaxNode) -> NameKind {
    let around = function.ancestors().skip(1).find_map(Item::cast);
    match around {
        Some(Item::Effect(_)) => NameKind::Operation,
        Some(Item::Trait(_) | Item::Impl(_)) => NameKind::TraitMember,
        Some(Item::Extern(_)) => NameKind::ForeignFunction,
        Some(
            Item::Fn(_) | Item::TypeDecl(_) | Item::BuiltInType(_) | Item::Const(_) | Item::Test(_),
        )
        | None => NameKind::Function,
    }
}

fn is_valid_name(name: &str, kind: NameKind) -> bool {
    // In the clauses of a `handle`, `resume` and `stop` are no names (GRM-06).
    if matches!(name, "_" | "resume" | "stop") || asterion_syntax::is_keyword(name) {
        return false;
    }
    let is_upper = matches!(
        kind,
        NameKind::Type
            | NameKind::Variant
            | NameKind::Effect
            | NameKind::Trait
            | NameKind::TypeParameter
    );
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    let fits = if is_upper {
        first.is_ascii_uppercase()
    } else {
        first.is_ascii_lowercase() || first == '_'
    };
    fits && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}
