//! Runs all steps from source files to checked code.

use std::mem;

use asterion_diag::{Diagnostic, Diagnostics, ErrorReported, Location, Severity};
use asterion_resolve::SourceMap;
use asterion_span::{Anchor, FileId, SourceFiles, Span, SymbolTable, TextSize, UnorderedMap};

use crate::files::{File, Source};
use crate::project::Project;

const PRELUDE: &str = include_str!("../../../../stdlib/src/prelude.ast");

/// What came out of [`compile`].
#[derive(Debug, Default)]
pub struct Compilation {
    /// Errors and warnings, sorted by their place.
    pub diagnostics: Vec<Diagnostic>,
    /// The files that the diagnostics refer to.
    pub files: SourceFiles,
    maps: UnorderedMap<FileId, SourceMap>,
}

impl Compilation {
    /// Where a node is.
    #[must_use]
    pub fn find(&self, anchor: Anchor) -> Option<Span> {
        let file = anchor.item.file;
        let range = self.maps.get(&file)?.find(anchor)?;
        Some(Span { file, range })
    }

    /// Whether something is wrong, and not just probably wrong.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        let mut diagnostics = self.diagnostics.iter();
        diagnostics.any(|diagnostic| diagnostic.severity() != Severity::Warning)
    }

    fn sort(&mut self) {
        let mut diagnostics = mem::take(&mut self.diagnostics);
        diagnostics.sort_by_cached_key(|diagnostic| self.position(diagnostic));
        self.diagnostics = diagnostics;
    }

    /// The path of the file, and the place in it.
    fn position(&self, diagnostic: &Diagnostic) -> Option<(String, TextSize)> {
        let span = match diagnostic.report().location() {
            Location::Text(span) => span,
            Location::Node(anchor) => self.find(anchor)?,
        };
        let path = self.files[span.file].path().to_owned();
        Some((path, span.range.start()))
    }
}

/// Compiles the files of a program.
#[must_use]
pub fn compile(sources: impl IntoIterator<Item = Source>) -> Compilation {
    let symbols = SymbolTable::default();
    let mut compilation = Compilation::default();
    let mut syntax = Diagnostics::default();
    let project = parse(sources, &symbols, &mut compilation.files, &mut syntax);
    let mut found = vec![syntax];
    if let Ok(project) = project {
        project.check(&mut found);
        for file in project.into_files() {
            compilation.maps.insert(file.id, file.map);
        }
    }
    let diagnostics = found.iter().flat_map(Diagnostics::iter);
    compilation.diagnostics = diagnostics.cloned().collect();
    compilation.sort();
    compilation
}

fn parse<'symbols>(
    sources: impl IntoIterator<Item = Source>,
    symbols: &'symbols SymbolTable,
    files: &mut SourceFiles,
    diagnostics: &mut Diagnostics,
) -> Result<Project<'symbols>, ErrorReported> {
    let prelude = Source {
        path: "prelude.ast".to_owned(),
        module: "prelude".to_owned(),
        text: PRELUDE.to_owned(),
    };
    let mut parse = |source| File::parse(source, files, symbols, diagnostics);
    Ok(Project {
        symbols,
        prelude: parse(prelude)?,
        others: sources.into_iter().map(parse).collect::<Result<_, _>>()?,
    })
}
