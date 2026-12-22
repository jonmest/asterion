//! The files of a program, and what can be found out about each one alone.

use asterion_diag::{Diagnostics, ErrorReported, Location, ice};
use asterion_resolve::{Declaration, ItemTree, Layer, Offer, PackageId, PackageTargets, SourceMap};
use asterion_span::{Anchor, FileId, SourceFiles, Span, SymbolTable, TextRange, TextSize};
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
    /// What it is compiled for (PKG-03).
    pub targets: PackageTargets,
    /// The other packages of the program that it does not depend on, and how it would list them.
    pub offers: Vec<Offer>,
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
    /// The path of the file in its package, which the program shows in messages (MOD-23).
    pub(crate) shown: String,
    /// Where each line starts, from the second one on.
    lines: Vec<TextSize>,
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
        let file = files.add(source.path.clone(), source.text.clone());
        Self::parse_added(source, package, file, symbols, diagnostics)
    }

    /// Parses a file that has its number already.
    pub(crate) fn parse_added(
        source: Source,
        package: PackageId,
        file: FileId,
        symbols: &SymbolTable,
        diagnostics: &mut Diagnostics,
    ) -> Result<Self, ErrorReported> {
        let origin = source.origin;
        let shown = shown_path(&source.path, &source.module, origin);
        let parsed = asterion_syntax::parse(&source.text);
        let ends = source.text.match_indices('\n');
        let lines = ends.filter_map(|(at, _)| TextSize::try_from(at + 1).ok());
        let lines = lines.collect();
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
            shown,
            lines,
            origin,
            map: SourceMap::new(&syntax, file, symbols),
            tree: asterion_resolve::item_tree(&syntax, file, symbols),
            declarations: asterion_resolve::declarations(&syntax, file, symbols),
            syntax,
            syntax_error,
        })
    }
}

impl File {
    /// Where a node is, as the program shows it: the path of the file in its package and the line
    /// (MODE-26).
    pub(crate) fn line(&self, anchor: Anchor) -> Option<String> {
        Some(format!("{}:{}", self.shown, self.line_number(anchor)?))
    }

    /// The line that a node starts in, counted from 1.
    pub(crate) fn line_number(&self, anchor: Anchor) -> Option<u32> {
        let start = self.map.find(anchor)?.start();
        let before = self.lines.partition_point(|line| *line <= start);
        u32::try_from(before + 1).ok()
    }

    /// The path of the file in its package, the line, and the column of `anchor`, as
    /// `src/app.ast:42:15`: the place of a call that `caller` gives (EXP-08).
    pub(crate) fn site(&self, anchor: Anchor) -> Option<String> {
        let range = self.map.find(anchor)?;
        let text = self.syntax.syntax().text().to_string();
        let before = text.get(..usize::from(range.start()))?;
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        let column = before.get(line_start..)?.chars().count() + 1;
        Some(format!("{}:{column}", self.line(anchor)?))
    }

    /// The same, and then the code there, on one line (MOD-23).
    pub(crate) fn place(&self, anchor: Anchor) -> Option<String> {
        let range = self.map.find(anchor)?;
        let text = self.syntax.syntax().text().to_string();
        let code = text.get(usize::from(range.start())..usize::from(range.end()))?;
        Some(format!("{}: {}", self.line(anchor)?, one_line(code)))
    }
}

/// The path of a file in its package, such as `src/shop/order.ast`. It does not depend on the
/// folder that the compiler was started in. A file outside of `src/` and `tests/` is shown with
/// the path of its module.
fn shown_path(path: &str, module: &str, origin: Origin) -> String {
    let path = path.replace('\\', "/");
    let own = format!("{module}.ast");
    let Some(before) = path.strip_suffix(&own) else {
        let name = path.rsplit('/').next().unwrap_or(&path);
        return name.to_owned();
    };
    let folder = match origin {
        Origin::Source => "src/",
        Origin::Tests => "tests/",
    };
    let is_in_folder = before == folder || before.ends_with(&format!("/{folder}"));
    if is_in_folder {
        return format!("{folder}{own}");
    }
    own
}

/// Code on one line: each line without the spaces around it, and a space between two lines unless
/// one of them is next to a bracket. A comma before a closing bracket is left out.
pub(crate) fn one_line(code: &str) -> String {
    let mut joined = String::new();
    let lines = code.lines().map(str::trim).filter(|line| !line.is_empty());
    for line in lines {
        let closes = line.starts_with([')', ']']);
        // A comma that the formatter adds after the last argument.
        if closes && joined.ends_with(',') {
            joined.pop();
        }
        let is_tight = joined.ends_with(['(', '[']) || closes;
        if !joined.is_empty() && !is_tight {
            joined.push(' ');
        }
        joined.push_str(line);
    }
    joined
}
