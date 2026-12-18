//! Runs all steps from source files to Core.

use std::mem;

use asterion_core::Program;
use asterion_diag::{Diagnostic, Diagnostics, ErrorReported, Location};
use asterion_resolve::SourceMap;
use asterion_span::{Anchor, FileId, SourceFiles, Span, SymbolTable, TextSize, UnorderedMap};

use crate::files::{File, Source};
use crate::project::Project;

const PRELUDE: &str = include_str!("../../../../stdlib/src/prelude.ast");

/// The other modules of the standard library.
const LIBRARY: [(&str, &str); 23] = [
    ("std/list", include_str!("../../../../stdlib/src/list.ast")),
    ("std/map", include_str!("../../../../stdlib/src/map.ast")),
    ("std/set", include_str!("../../../../stdlib/src/set.ast")),
    (
        "std/array",
        include_str!("../../../../stdlib/src/array.ast"),
    ),
    (
        "std/clock",
        include_str!("../../../../stdlib/src/clock.ast"),
    ),
    (
        "std/console",
        include_str!("../../../../stdlib/src/console.ast"),
    ),
    ("std/env", include_str!("../../../../stdlib/src/env.ast")),
    (
        "std/files",
        include_str!("../../../../stdlib/src/files.ast"),
    ),
    (
        "std/foreign",
        include_str!("../../../../stdlib/src/foreign.ast"),
    ),
    (
        "std/random",
        include_str!("../../../../stdlib/src/random.ast"),
    ),
    (
        "std/string",
        include_str!("../../../../stdlib/src/string.ast"),
    ),
    (
        "std/number",
        include_str!("../../../../stdlib/src/number.ast"),
    ),
    ("std/i8", include_str!("../../../../stdlib/src/i8.ast")),
    ("std/i16", include_str!("../../../../stdlib/src/i16.ast")),
    ("std/i32", include_str!("../../../../stdlib/src/i32.ast")),
    ("std/i64", include_str!("../../../../stdlib/src/i64.ast")),
    ("std/u8", include_str!("../../../../stdlib/src/u8.ast")),
    ("std/u16", include_str!("../../../../stdlib/src/u16.ast")),
    ("std/u32", include_str!("../../../../stdlib/src/u32.ast")),
    ("std/u64", include_str!("../../../../stdlib/src/u64.ast")),
    (
        "std/usize",
        include_str!("../../../../stdlib/src/usize.ast"),
    ),
    ("std/f32", include_str!("../../../../stdlib/src/f32.ast")),
    ("std/f64", include_str!("../../../../stdlib/src/f64.ast")),
];

/// What came out of [`compile`].
#[derive(Debug, Default)]
pub struct Compilation {
    /// The program, unless it has errors.
    pub program: Option<Program>,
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
        compilation.program = project.compile(&mut found);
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
    let library = |module: &str, text: &str| Source {
        path: format!("{module}.ast"),
        module: module.to_owned(),
        text: text.to_owned(),
    };
    let mut parse = |source| File::parse(source, files, symbols, diagnostics);
    let prelude = parse(library("prelude", PRELUDE))?;
    let modules = LIBRARY
        .iter()
        .map(|(module, text)| parse(library(module, text)));
    let modules = modules.collect::<Result<_, _>>()?;
    Ok(Project {
        symbols,
        prelude,
        library: modules,
        others: sources.into_iter().map(parse).collect::<Result<_, _>>()?,
    })
}
