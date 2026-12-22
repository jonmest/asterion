//! Runs all steps from source files to Core.

use std::mem;

use asterion_core::Program;
use asterion_diag::{Diagnostic, Diagnostics, ErrorReported, Location};
use asterion_resolve::{PackageId, SourceMap};
use asterion_span::{
    Anchor, FileId, ItemId, SourceFiles, Span, SymbolTable, TextSize, UnorderedMap, UnorderedSet,
};

use crate::code::text::packed::{PackedError, ReadPacked};
use crate::files::{File, Origin, Package, Source};
use crate::project::{Index, Link, Prepared, Project};
use crate::surface::{Apis, Surface};
use crate::trust::Audited;

const PRELUDE: &str = include_str!("../../../../stdlib/src/prelude.ast");

/// The other modules of the standard library.
const LIBRARY: &[(&str, &str)] = &[
    ("std/args", include_str!("../../../../stdlib/src/args.ast")),
    (
        "std/packed",
        include_str!("../../../../stdlib/src/packed.ast"),
    ),
    ("std/path", include_str!("../../../../stdlib/src/path.ast")),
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
    ("std/aws", include_str!("../../../../stdlib/src/aws.ast")),
    (
        "std/clock",
        include_str!("../../../../stdlib/src/clock.ast"),
    ),
    (
        "std/console",
        include_str!("../../../../stdlib/src/console.ast"),
    ),
    ("std/csv", include_str!("../../../../stdlib/src/csv.ast")),
    (
        "std/crypto",
        include_str!("../../../../stdlib/src/crypto.ast"),
    ),
    (
        "std/crypto/aead",
        include_str!("../../../../stdlib/src/crypto/aead.ast"),
    ),
    (
        "std/crypto/agreement",
        include_str!("../../../../stdlib/src/crypto/agreement.ast"),
    ),
    (
        "std/crypto/digest",
        include_str!("../../../../stdlib/src/crypto/digest.ast"),
    ),
    (
        "std/crypto/keys",
        include_str!("../../../../stdlib/src/crypto/keys.ast"),
    ),
    (
        "std/crypto/signature",
        include_str!("../../../../stdlib/src/crypto/signature.ast"),
    ),
    (
        "std/crypto/token",
        include_str!("../../../../stdlib/src/crypto/token.ast"),
    ),
    (
        "std/dynamo",
        include_str!("../../../../stdlib/src/dynamo.ast"),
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
    ("std/log", include_str!("../../../../stdlib/src/log.ast")),
    (
        "std/metrics",
        include_str!("../../../../stdlib/src/metrics.ast"),
    ),
    ("std/net", include_str!("../../../../stdlib/src/net.ast")),
    (
        "std/postgres",
        include_str!("../../../../stdlib/src/postgres.ast"),
    ),
    (
        "std/remote",
        include_str!("../../../../stdlib/src/remote.ast"),
    ),
    (
        "std/crypto/password",
        include_str!("../../../../stdlib/src/crypto/password.ast"),
    ),
    (
        "std/random",
        include_str!("../../../../stdlib/src/random.ast"),
    ),
    (
        "std/regex",
        include_str!("../../../../stdlib/src/regex.ast"),
    ),
    (
        "std/string",
        include_str!("../../../../stdlib/src/string.ast"),
    ),
    (
        "std/trace",
        include_str!("../../../../stdlib/src/trace.ast"),
    ),
    (
        "std/kafka",
        include_str!("../../../../stdlib/src/kafka.ast"),
    ),
    ("std/uuid", include_str!("../../../../stdlib/src/uuid.ast")),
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
    (
        "std/resilience",
        include_str!("../../../../stdlib/src/resilience.ast"),
    ),
    (
        "std/cache",
        include_str!("../../../../stdlib/src/cache.ast"),
    ),
    ("std/toml", include_str!("../../../../stdlib/src/toml.ast")),
    ("std/yaml", include_str!("../../../../stdlib/src/yaml.ast")),
    (
        "std/settings",
        include_str!("../../../../stdlib/src/settings.ast"),
    ),
];

/// What came out of [`compile`].
#[derive(Debug, Default)]
pub struct Compilation {
    /// The program, unless it has errors.
    pub program: Option<Program>,
    /// What other packages can see of the program, unless it has errors (PKG-14).
    pub surface: Option<Surface>,
    /// The APIs of the program, as other programs see them, unless it has errors (PRG-25).
    pub apis: Apis,
    /// What each dependency of the program can do, unless the program has errors (PKG-12).
    pub audit: Vec<Audited>,
    /// The public functions of the program itself, in declaration order.
    pub public_functions: Vec<ItemId>,
    /// The system effects in the row of `main`, sorted: everything that the program can do to the
    /// outside world (PRG-03). Empty if there is no `main`, or if the program has errors.
    pub effects: Vec<String>,
    /// Errors and warnings, sorted by their place.
    pub diagnostics: Vec<Diagnostic>,
    /// The files that the diagnostics refer to.
    pub files: SourceFiles,
    /// What is at each place of the code. Only [`analyze`] fills it.
    pub index: Index,
    maps: UnorderedMap<FileId, SourceMap>,
    /// The path of the module in each file, such as `ui/page`.
    modules: UnorderedMap<FileId, String>,
    /// The files of the standard library.
    library_files: UnorderedSet<FileId>,
}

impl Compilation {
    /// Where a node is.
    #[must_use]
    pub fn find(&self, anchor: Anchor) -> Option<Span> {
        let file = anchor.item.file;
        let range = self.maps.get(&file)?.find(anchor)?;
        Some(Span { file, range })
    }

    /// Whether a file belongs to the standard library.
    #[must_use]
    pub fn is_library(&self, file: FileId) -> bool {
        self.library_files.contains(&file)
    }

    /// The path of the module in a file, such as `ui/page`, as other modules import it.
    #[must_use]
    pub fn module_of(&self, file: FileId) -> Option<&str> {
        self.modules.get(&file).map(String::as_str)
    }

    /// Puts the messages in the order of the code, and leaves out those that say again what one
    /// before them in the file said.
    fn sort(&mut self) {
        let mut diagnostics = mem::take(&mut self.diagnostics);
        diagnostics.sort_by_cached_key(|diagnostic| self.position(diagnostic));
        let mut seen = UnorderedSet::default();
        diagnostics.retain(|diagnostic| {
            let report = diagnostic.report();
            let file = self.position(diagnostic).map(|(file, _)| file);
            !report.is_once() || seen.insert((file, report.message().to_owned()))
        });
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

/// The standard library after every step that does not depend on the program that uses it: parsed,
/// with its names resolved, checked, and turned into Core. These steps take most of the time that
/// a small program needs, so a caller that compiles several programs makes this once and passes it
/// to each compilation. What a compilation gives never depends on the programs that the same
/// library was used for before.
pub struct Library {
    /// Its names. Each compilation adds those of its program to a copy.
    symbols: SymbolTable,
    /// Its files. Those of a program come after them.
    files: SourceFiles,
    /// The problems that parsing found.
    syntax: Diagnostics,
    /// What the steps made of it, unless it could not be parsed.
    prepared: Result<Prepared, ErrorReported>,
}

impl Library {
    /// What the steps made of it, unless it could not be parsed.
    pub(crate) fn prepared(&self) -> Option<&Prepared> {
        self.prepared.as_ref().ok()
    }

    /// The module of the standard library in a file, such as `std/list` or `prelude`, if the file
    /// is one of its files.
    #[must_use]
    pub fn module_of(&self, file: FileId) -> Option<&str> {
        let mut files = self.files.iter();
        let (_, found) = files.find(|(id, _)| *id == file)?;
        found.path().strip_suffix(".ast")
    }

    /// Runs the steps on the standard library.
    #[must_use]
    pub fn new() -> Self {
        let symbols = SymbolTable::default();
        let mut files = SourceFiles::default();
        let mut syntax = Diagnostics::default();
        let parsed = parse_library(&symbols, &mut files, &mut syntax);
        let prepared = parsed.map(|parsed| Prepared::new(&symbols, parsed.prelude, parsed.modules));
        Self {
            symbols,
            files,
            syntax,
            prepared,
        }
    }
}

impl Default for Library {
    fn default() -> Self {
        Self::new()
    }
}

/// Compiles the files of a program that is one package without dependencies.
#[must_use]
pub fn compile(library: &Library, sources: impl IntoIterator<Item = Source>) -> Compilation {
    compile_packages(
        library,
        vec![Package {
            sources: sources.into_iter().collect(),
            ..Package::default()
        }],
    )
}

/// The standard library that the compiler brings: the path and the text of each module, in a
/// fixed order.
pub fn library() -> impl Iterator<Item = (&'static str, &'static str)> {
    [("prelude", PRELUDE)]
        .into_iter()
        .chain(LIBRARY.iter().copied())
}

/// Compiles a program. The first package is the program itself, and the others are the packages
/// that it needs.
#[must_use]
pub fn compile_packages(library: &Library, packages: Vec<Package>) -> Compilation {
    compile_with(library, packages, &no_files)
}

/// Compiles a program as [`compile_packages`] does, with a function that reads the files for
/// `std/packed` (PRG-54).
#[must_use]
pub fn compile_with(
    library: &Library,
    packages: Vec<Package>,
    packed: &ReadPacked<'_>,
) -> Compilation {
    run(library, packages, packed, Wanted::Program)
}

/// A program that comes without files cannot have packed ones.
pub(crate) fn no_files(_package: usize, _path: &str) -> Result<Vec<u8>, PackedError> {
    Err(PackedError::NoFiles)
}

/// Compiles a program as [`compile_packages`] does, and also finds out what is at each place of
/// its code, for an editor.
#[must_use]
pub fn analyze(library: &Library, packages: Vec<Package>) -> Compilation {
    analyze_with(library, packages, &no_files)
}

/// Compiles a program as [`analyze`] does, with a function that reads the files for `std/packed`.
#[must_use]
pub fn analyze_with(
    library: &Library,
    packages: Vec<Package>,
    packed: &ReadPacked<'_>,
) -> Compilation {
    run(library, packages, packed, Wanted::Index)
}

/// What a compilation is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wanted {
    /// The program and its problems.
    Program,
    /// Also its [`Index`].
    Index,
}

fn run(
    library: &Library,
    packages: Vec<Package>,
    packed: &ReadPacked<'_>,
    wanted: Wanted,
) -> Compilation {
    let symbols = library.symbols.clone();
    let mut compilation = Compilation {
        files: library.files.clone(),
        ..Compilation::default()
    };
    for (file, _) in library.files.iter() {
        compilation.library_files.insert(file);
    }
    let mut syntax = library.syntax.clone();
    let parsed = library.prepared.as_ref().ok().map(|prepared| {
        let project = parse(
            packages,
            &symbols,
            prepared,
            &mut compilation.files,
            &mut syntax,
        );
        (
            prepared,
            project.map(|project| Project { packed, ..project }),
        )
    });
    let mut found = vec![syntax];
    if let Some((prepared, Ok(project))) = parsed {
        let mut index = Index::default();
        let wanted = (wanted == Wanted::Index).then_some(&mut index);
        if let Some(compiled) = project.compile(prepared, &mut found, wanted) {
            compilation.program = Some(compiled.program);
            compilation.surface = Some(compiled.surface);
            compilation.apis = compiled.apis;
            compilation.audit = compiled.audit;
            compilation.public_functions = compiled.public_functions;
            compilation.effects = compiled.effects;
        }
        let modules = project.modules();
        for file in project.files() {
            compilation.maps.insert(file.id, file.map.clone());
            let module = modules.path_of(file.id);
            let module = module.unwrap_or_else(|| file.module.clone());
            compilation.modules.insert(file.id, module);
        }
        if let Some(kept) = &mut index.kept {
            kept.files = project.others;
            kept.symbols = symbols;
        }
        compilation.index = index;
    }
    let diagnostics = found.iter().flat_map(Diagnostics::iter);
    compilation.diagnostics = diagnostics.cloned().collect();
    compilation.sort();
    compilation
}

/// The parsed files of the standard library.
struct Parsed {
    prelude: File,
    /// The other modules.
    modules: Vec<File>,
}

/// Parses the standard library.
fn parse_library(
    symbols: &SymbolTable,
    files: &mut SourceFiles,
    diagnostics: &mut Diagnostics,
) -> Result<Parsed, ErrorReported> {
    let library = |module: &str, text: &str| Source {
        path: format!("{module}.ast"),
        module: module.to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    };
    let mut parse = |source| File::parse(source, PackageId::LIBRARY, files, symbols, diagnostics);
    let prelude = parse(library("prelude", PRELUDE))?;
    let modules = LIBRARY
        .iter()
        .map(|(module, text)| parse(library(module, text)));
    let modules = modules.collect::<Result<_, _>>()?;
    Ok(Parsed { prelude, modules })
}

/// Parses the files of the packages, which come after those of the standard library.
fn parse<'program>(
    packages: Vec<Package>,
    symbols: &'program SymbolTable,
    library: &'program Prepared,
    files: &mut SourceFiles,
    diagnostics: &mut Diagnostics,
) -> Result<Project<'program>, ErrorReported> {
    let mut parse = |source, package| File::parse(source, package, files, symbols, diagnostics);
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
        prelude: &library.prelude,
        library: &library.modules,
        others,
        packages: links,
        packed: &no_files,
    })
}
