//! The files of a program, and what can be found out about each one alone.

use asterion_diag::{Diagnostics, ErrorReported, Location, ice};
use asterion_resolve::{Declaration, ItemTree, Layer, PackageId, SourceMap};
use asterion_span::{FileId, SourceFiles, Span, SymbolTable, TextRange};
use asterion_syntax::ast::{AstNode, SourceFile};

/// Whether a source file is in the `tests/` folder next to `src/` (MOD-03).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Origin {
    /// In `src/`, or in another folder of the package.
    #[default]
    Source,
    /// In the `tests/` folder next to `src/`.
    Tests,
}

/// A source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// The path that messages show.
    pub path: String,
    /// The path that imports use, such as `domain/order` (MOD-01).
    pub module: String,
    /// The content.
    pub text: String,
    /// Where the file is in its package.
    pub origin: Origin,
}

/// A package: a program, or code that programs and other packages use (PKG-01).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Package {
    /// The name that other packages import it with.
    pub name: Option<String>,
    /// The versions that its version is compatible with, such as `1.x`, if it has a version.
    /// Two packages with different texts here cannot stand in for each other (PKG-14).
    pub line: Option<String>,
    /// The packages that it may import.
    pub dependencies: Vec<Dependency>,
    /// The layers that its modules belong to (PKG-09).
    pub layers: Vec<Layer>,
    /// Its files.
    pub sources: Vec<Source>,
}

/// A package that another one may import (PKG-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dependency {
    /// The name that imports start with.
    pub name: String,
    /// Its place in the list of all packages.
    pub package: usize,
    /// Which modules may import it.
    pub used: Used,
}

/// Which modules of a package may import a dependency.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Used {
    /// All of them.
    #[default]
    Everywhere,
    /// Only in test files (PKG-18).
    InTests,
}

/// A file after parsing.
pub(crate) struct File {
    pub(crate) id: FileId,
    pub(crate) package: PackageId,
    pub(crate) module: String,
    pub(crate) origin: Origin,
    pub(crate) syntax: SourceFile,
    pub(crate) map: SourceMap,
    pub(crate) tree: ItemTree,
    pub(crate) declarations: Vec<Declaration>,
    /// Proof that the parser reported errors, if it did.
    pub(crate) syntax_error: Option<ErrorReported>,
}

impl File {
    /// Adds a file to `files` and parses it.
    pub(crate) fn parse(
        source: Source,
        package: PackageId,
        files: &mut SourceFiles,
        symbols: &SymbolTable,
        diagnostics: &mut Diagnostics,
    ) -> Result<Self, ErrorReported> {
        let origin = source.origin;
        let parsed = asterion_syntax::parse(&source.text);
        let file = files.add(source.path, source.text);
        let mut syntax_error = None;
        for error in parsed.errors() {
            syntax_error = Some(diagnostics.error(error.report(file)));
        }
        let Some(syntax) = SourceFile::cast(parsed.syntax()) else {
            let range = TextRange::default();
            let place = Location::Text(Span { file, range });
            return Err(ice!(diagnostics, place, "parsing a file gives no file"));
        };
        Ok(Self {
            id: file,
            package,
            module: source.module,
            origin,
            map: SourceMap::new(&syntax, file, symbols),
            tree: asterion_resolve::item_tree(&syntax, file, symbols),
            declarations: asterion_resolve::declarations(&syntax, file, symbols),
            syntax,
            syntax_error,
        })
    }
}
