//! Runs all steps from source files to Core.

use std::mem;

use asterion_core::Program;
use asterion_diag::{Diagnostic, Diagnostics, ErrorReported, Location};
use asterion_resolve::{PackageId, SourceMap};
use asterion_span::{Anchor, FileId, SourceFiles, Span, SymbolTable, TextSize, UnorderedMap};

use crate::files::{File, Origin, Package, Source};
use crate::project::{Link, Project};
use crate::surface::Surface;
use crate::trust::Audited;

const PRELUDE: &str = include_str!("../../../../stdlib/src/prelude.ast");

/// The other modules of the standard library.
const LIBRARY: [(&str, &str); 32] = [
    (
        "std/option",
        include_str!("../../../../stdlib/src/option.ast"),
    ),
    (
        "std/result",
        include_str!("../../../../stdlib/src/result.ast"),
    ),
    ("std/list", include_str!("../../../../stdlib/src/list.ast")),
    ("std/map", include_str!("../../../../stdlib/src/map.ast")),
    ("std/set", include_str!("../../../../stdlib/src/set.ast")),
    (
        "std/decimal",
        include_str!("../../../../stdlib/src/decimal.ast"),
    ),
    (
        "std/array",
        include_str!("../../../../stdlib/src/array.ast"),
    ),
    (
        "std/async",
        include_str!("../../../../stdlib/src/async.ast"),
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
    ("std/http", include_str!("../../../../stdlib/src/http.ast")),
    ("std/net", include_str!("../../../../stdlib/src/net.ast")),
    (
        "std/random",
        include_str!("../../../../stdlib/src/random.ast"),
    ),
    (
        "std/string",
        include_str!("../../../../stdlib/src/string.ast"),
    ),
    (
        "std/testing",
        include_str!("../../../../stdlib/src/testing.ast"),
    ),
    (
        "std/number",
        include_str!("../../../../stdlib/src/number.ast"),
    ),
    ("std/i8", include_str!("../../../../stdlib/src/i8.ast")),
    ("std/i16", include_str!("../../../../stdlib/src/i16.ast")),
    ("std/char", include_str!("../../../../stdlib/src/char.ast")),
    ("std/json", include_str!("../../../../stdlib/src/json.ast")),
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
    /// What other packages can see of the program, unless it has errors (PKG-14).
    pub surface: Option<Surface>,
    /// What each dependency of the program can do, unless the program has errors (PKG-12).
    pub audit: Vec<Audited>,
    /// The system effects in the row of `main`, sorted: everything that the program can do to the
    /// outside world (PRG-03). Empty if there is no `main`, or if the program has errors.
    pub effects: Vec<String>,
    /// Errors and warnings, sorted by their place.
    pub diagnostics: Vec<Diagnostic>,
    /// The files that the diagnostics refer to.
    pub files: SourceFiles,
    maps: UnorderedMap<FileId, SourceMap>,
    /// The path of the module in each file, such as `ui/page`.
    modules: UnorderedMap<FileId, String>,
}

impl Compilation {
    /// Where a node is.
    #[must_use]
    pub fn find(&self, anchor: Anchor) -> Option<Span> {
        let file = anchor.item.file;
        let range = self.maps.get(&file)?.find(anchor)?;
        Some(Span { file, range })
    }

    /// The path of the module in a file, such as `ui/page`, as other modules import it.
    #[must_use]
    pub fn module_of(&self, file: FileId) -> Option<&str> {
        self.modules.get(&file).map(String::as_str)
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

/// Compiles the files of a program that is one package without dependencies.
#[must_use]
pub fn compile(sources: impl IntoIterator<Item = Source>) -> Compilation {
    compile_packages(vec![Package {
        sources: sources.into_iter().collect(),
        ..Package::default()
    }])
}

/// The standard library that the compiler brings: the path and the text of each module, in a
/// fixed order.
pub fn library() -> impl Iterator<Item = (&'static str, &'static str)> {
    [("prelude", PRELUDE)].into_iter().chain(LIBRARY)
}

/// Compiles a program. The first package is the program itself, and the others are the packages
/// that it needs.
#[must_use]
pub fn compile_packages(packages: Vec<Package>) -> Compilation {
    let symbols = SymbolTable::default();
    let mut compilation = Compilation::default();
    let mut syntax = Diagnostics::default();
    let project = parse(packages, &symbols, &mut compilation.files, &mut syntax);
    let mut found = vec![syntax];
    if let Ok(project) = project {
        if let Some(compiled) = project.compile(&mut found) {
            compilation.program = Some(compiled.program);
            compilation.surface = Some(compiled.surface);
            compilation.audit = compiled.audit;
            compilation.effects = compiled.effects;
        }
        let modules = project.modules();
        for file in project.into_files() {
            compilation.maps.insert(file.id, file.map);
            let module = modules.path_of(file.id).unwrap_or(file.module);
            compilation.modules.insert(file.id, module);
        }
    }
    let diagnostics = found.iter().flat_map(Diagnostics::iter);
    compilation.diagnostics = diagnostics.cloned().collect();
    compilation.sort();
    compilation
}

fn parse<'symbols>(
    packages: Vec<Package>,
    symbols: &'symbols SymbolTable,
    files: &mut SourceFiles,
    diagnostics: &mut Diagnostics,
) -> Result<Project<'symbols>, ErrorReported> {
    let library = |module: &str, text: &str| Source {
        path: format!("{module}.ast"),
        module: module.to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    };
    let mut parse = |source, package| File::parse(source, package, files, symbols, diagnostics);
    let prelude = parse(library("prelude", PRELUDE), PackageId::LIBRARY)?;
    let modules = LIBRARY
        .iter()
        .map(|(module, text)| parse(library(module, text), PackageId::LIBRARY));
    let modules = modules.collect::<Result<_, _>>()?;
    let mut others = Vec::new();
    let mut links = Vec::new();
    for (index, package) in packages.into_iter().enumerate() {
        let id = PackageId::at(index);
        for source in package.sources {
            others.push(parse(source, id)?);
        }
        links.push(Link {
            package: id,
            name: package.name,
            line: package.line,
            dependencies: package.dependencies,
            layers: package.layers,
            offers: package.offers,
        });
    }
    Ok(Project {
        symbols,
        prelude,
        library: modules,
        others,
        packages: links,
    })
}
