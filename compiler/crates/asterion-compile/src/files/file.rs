//! What can be found out about each file of a program alone.

use std::mem;

use asterion_diag::{Diagnostics, ErrorReported, Location, ice};
use asterion_resolve::{AfterDeriving, Declaration, ItemTree, PackageId};
use asterion_span::{Anchor, FileId, SourceFiles, Span, SymbolTable, TextRange, TextSize};
use asterion_syntax::ast::{AstNode, SourceFile};
use asterion_syntax::{Parse, SyntaxElement, SyntaxError};

use crate::files::{Added, Excerpt, Origin, Parsed, Source, module_path};

/// What the compiler reads as a file, after parsing. That depends on nothing but the text, so several
/// processors can read files at the same time.
pub(crate) struct Read {
    path: String,
    module: String,
    origin: Origin,
    /// The text that messages show, for a file that has no number yet.
    text: String,
    /// What the text of the file does not have, if it is no whole file.
    added: Option<Added>,
    /// Where each line starts, from the second one on.
    lines: Vec<TextSize>,
    syntax: Parse,
}

impl Read {
    /// A whole file.
    pub(crate) fn file(source: Source) -> Self {
        let Source {
            path,
            module,
            text,
            origin,
        } = source;
        let known = Self::known(path, module, &text);
        Self {
            origin,
            text,
            ..known
        }
    }

    /// A whole file of the standard library, whose text somebody has already.
    pub(crate) fn known(path: String, module: String, text: &str) -> Self {
        Self {
            path,
            module,
            origin: Origin::Source,
            text: String::new(),
            added: None,
            lines: line_starts(text),
            syntax: asterion_syntax::parse(text),
        }
    }

    /// Code that is not a whole file.
    pub(crate) fn excerpt(excerpt: Excerpt) -> Self {
        let Excerpt {
            source,
            code,
            added,
        } = excerpt;
        Self {
            added: Some(added),
            lines: line_starts(&code),
            syntax: asterion_syntax::parse(&code),
            path: source.path,
            module: source.module,
            origin: source.origin,
            text: source.text,
        }
    }

    /// Whether it imports a module for which `is_one` is true.
    pub(crate) fn imports(&self, is_one: &dyn Fn(&str) -> bool) -> bool {
        let file = SourceFile::cast(self.syntax.syntax());
        file.is_some_and(|file| asterion_resolve::imported_paths(&file).any(|path| is_one(&path)))
    }
}

/// Where each line of a text starts, from the second one on.
fn line_starts(text: &str) -> Vec<TextSize> {
    let ends = text.match_indices('\n');
    ends.filter_map(|(at, _)| TextSize::try_from(at + 1).ok())
        .collect()
}

/// A file after parsing.
pub(crate) struct File {
    pub(crate) id: FileId,
    pub(crate) package: PackageId,
    pub(crate) module: String,
    /// The path of the file in its package, which the program shows in messages (MOD-23).
    pub(crate) shown: String,
    /// The folder that it is in, from the folder of the modules.
    pub(crate) folder: String,
    /// Where each line starts, from the second one on.
    lines: Vec<TextSize>,
    pub(crate) origin: Origin,
    pub(crate) parsed: Parsed,
    /// What the compiler added to the text, if it is no whole file.
    pub(crate) added: Option<Added>,
    pub(crate) tree: ItemTree,
    /// Proof that the parser reported errors, if it did.
    pub(crate) syntax_error: Option<ErrorReported>,
}

impl File {
    /// Adds a file to `files`.
    pub(crate) fn new(
        mut read: Read,
        package: PackageId,
        files: &mut SourceFiles,
        symbols: &SymbolTable,
        diagnostics: &mut Diagnostics,
    ) -> Result<Self, ErrorReported> {
        let file = files.add(read.path.clone(), mem::take(&mut read.text));
        Self::added(read, package, file, symbols, diagnostics)
    }

    /// A file that has its number already.
    pub(crate) fn added(
        read: Read,
        package: PackageId,
        file: FileId,
        symbols: &SymbolTable,
        diagnostics: &mut Diagnostics,
    ) -> Result<Self, ErrorReported> {
        let Read {
            path,
            module,
            origin,
            added,
            lines,
            syntax: parsed,
            text: _,
        } = read;
        let shown = shown_path(&path, &module, origin);
        let folder = module_path::folder_of(&path.replace('\\', "/"), &module);
        let folder = folder.to_owned();
        let mut syntax_error = None;
        for error in parsed.errors() {
            let range = added.map_or(error.range, |added| added.in_text(error.range));
            let error = SyntaxError {
                range,
                ..error.clone()
            };
            syntax_error = Some(diagnostics.error(error.report(file)));
        }
        let Some(syntax) = SourceFile::cast(parsed.syntax()) else {
            let range = TextRange::default();
            let place = Location::Text(Span { file, range });
            return Err(ice!(diagnostics, place, "parsing a file gives no file"));
        };
        let declarations = asterion_resolve::declarations(&syntax, file, symbols);
        let tree = asterion_resolve::item_tree_with(&syntax, &declarations, file, symbols);
        Ok(Self {
            id: file,
            package,
            module,
            shown,
            folder,
            lines,
            origin,
            parsed: Parsed::new(syntax, declarations, tree.imports_id),
            added,
            tree,
            syntax_error,
        })
    }
}

impl File {
    /// Adds the implementations of the names for several traits after `deriving`, which are known once
    /// the names of all files are (TYP-101).
    pub(crate) fn derive(&mut self, several: &AfterDeriving, symbols: &SymbolTable) {
        let syntax = self.syntax().clone();
        let declared = asterion_resolve::declarations_with(&syntax, self.id, symbols, several);
        self.tree = asterion_resolve::item_tree_with(&syntax, &declared, self.id, symbols);
        self.parsed = Parsed::new(syntax, declared, self.tree.imports_id);
    }

    pub(crate) fn syntax(&self) -> &SourceFile {
        self.parsed.syntax()
    }

    /// Its declarations, in the order of the text.
    pub(crate) fn declarations(&self) -> &[Declaration] {
        self.parsed.declarations()
    }

    /// Whether only tests use it (MOD-03).
    pub(crate) fn is_test(&self) -> bool {
        self.origin != Origin::Source || self.module.ends_with("_test")
    }

    /// Where a node is, as the program shows it: the path of the file in its package and the line
    /// (MODE-26).
    pub(crate) fn line(&self, anchor: Anchor) -> Option<String> {
        Some(format!("{}:{}", self.shown, self.line_number(anchor)?))
    }

    /// The line that a node starts in, counted from 1.
    pub(crate) fn line_number(&self, anchor: Anchor) -> Option<u32> {
        let start = self.parsed.find(anchor)?.start();
        let before = self.lines.partition_point(|line| *line <= start);
        u32::try_from(before + 1).ok()
    }

    /// The path of the file in its package, the line, and the column of `anchor`, as
    /// `src/app.ast:42:15`: the place of a call that `caller` gives (EXP-08).
    pub(crate) fn site(&self, anchor: Anchor) -> Option<String> {
        let range = self.parsed.find(anchor)?;
        let line = self.lines.partition_point(|line| *line <= range.start());
        let line = line.checked_sub(1).and_then(|line| self.lines.get(line));
        let before = TextRange::new(line.copied().unwrap_or_default(), range.start());
        let column = self.text_at(before).chars().count() + 1;
        Some(format!("{}:{column}", self.line(anchor)?))
    }

    /// The same, and then the code there, on one line (MOD-23).
    pub(crate) fn place(&self, anchor: Anchor) -> Option<String> {
        Some(format!("{}: {}", self.line(anchor)?, self.code(anchor)?))
    }

    /// The code at a place, on one line.
    pub(crate) fn code(&self, anchor: Anchor) -> Option<String> {
        Some(one_line(&self.text_at(self.parsed.find(anchor)?)))
    }

    /// The text of a range, without a look at all of the file.
    fn text_at(&self, range: TextRange) -> String {
        let all = self.syntax().syntax();
        let around = match all.covering_element(range) {
            SyntaxElement::Node(node) => Some(node),
            SyntaxElement::Token(token) => token.parent(),
        };
        let around = around.unwrap_or_else(|| all.clone());
        let start = around.text_range().start();
        let inside = TextRange::new(range.start() - start, range.end() - start);
        around.text().slice(inside).to_string()
    }
}

/// The path of a file in its package, such as `src/shop/order.ast`. It does not depend on the
/// folder that the compiler was started in. A file outside of `src/` and `tests/` is shown with
/// the path of its module.
fn shown_path(path: &str, module: &str, origin: Origin) -> String {
    let path = path.replace('\\', "/");
    let Some(before) = module_path::root_of(&path, module) else {
        let name = path.rsplit('/').next().unwrap_or(&path);
        return name.to_owned();
    };
    let own = path.get(before.len()..).unwrap_or_default().to_owned();
    let folders: &[&str] = match origin {
        Origin::Source => &["src/"],
        Origin::Tests => &["tests/"],
        // Test files can have examples too.
        Origin::Example => &["src/", "tests/"],
    };
    let mut folders = folders.iter();
    let folder =
        folders.find(|folder| before == **folder || before.ends_with(&format!("/{folder}")));
    folder.map_or(own.clone(), |folder| format!("{folder}{own}"))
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
