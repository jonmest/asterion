//! Runs all steps from source files to Core.

use std::mem;
use std::sync::Arc;

use asterion_core::Program;
use asterion_diag::{Diagnostic, Diagnostics, Edit, ErrorReported, Location, Severity};
use asterion_resolve::PackageId;
use asterion_span::{
    Anchor, Cores, FileId, ItemId, SourceFiles, Span, SymbolTable, TextSize, UnorderedMap,
    UnorderedSet,
};
use asterion_spec::SpecRule;

use crate::code::text::packed::{PackedError, ReadPacked};
use crate::files::connections::{self, Connection, MadeFiles};
use crate::files::{Added, File, Package, Parsed, Read, Source};
use crate::library::{Library, Part};
use crate::project::{Index, Link, LookedAt, Prepared, Project};
use crate::surface::{Apis, Surface};
use crate::trust::Audited;

/// A use of `echo` or `todo` of the prelude, or a hole, which a program that is built does not have (PRG-77).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfinished {
    /// Its name, or a hole as it is written, such as `?rest`.
    pub name: String,
    /// The path of the file in its package, and the line.
    pub place: String,
}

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
    /// The system effects that each function, value, and implementation of a dependency gives to
    /// whoever uses it, sorted (PKG-11). Those that give none are left out.
    pub given: UnorderedMap<ItemId, Vec<String>>,
    /// The public functions, values, and implementations of the program itself, in the order of the
    /// declarations.
    pub public: Vec<ItemId>,
    /// The system effects in the row of `main`, sorted: everything that the program can do to the
    /// outside world (PRG-03). Empty if there is no `main`, or if the program has errors.
    pub effects: Vec<String>,
    /// Where the program uses `echo` and `todo` outside of its tests (PRG-77). Empty if it has
    /// errors.
    pub unfinished: Vec<Unfinished>,
    /// Errors and warnings, sorted by their place.
    pub diagnostics: Vec<Diagnostic>,
    /// The files that the diagnostics refer to.
    pub files: SourceFiles,
    /// What is at each place of the code. Only [`analyze`] fills it.
    pub index: Index,
    /// The files that connect both sides of the APIs of the program, as they have to be. Only
    /// [`connections`] fills it.
    pub connections: Vec<Connection>,
    maps: UnorderedMap<FileId, Parsed>,
    /// What the compiler added to the text of files that are no whole ones.
    added: UnorderedMap<FileId, Added>,
    /// The path of the module in each file, such as `ui/page`.
    modules: UnorderedMap<FileId, String>,
    /// The path of the module that others import a declaration from, if an index passes it on.
    passed_on: UnorderedMap<ItemId, String>,
    /// The place of the package of each file in the list of all packages.
    packages: UnorderedMap<FileId, usize>,
    /// The files of the standard library.
    library_files: UnorderedSet<FileId>,
    /// The files that `asterion api write` made.
    made: MadeFiles,
}

impl Compilation {
    /// Where a node is.
    #[must_use]
    pub fn find(&self, anchor: Anchor) -> Option<Span> {
        let file = anchor.item.file;
        let range = self.maps.get(&file)?.find(anchor)?;
        let added = self.added.get(&file);
        let range = added.map_or(range, |added| added.in_text(range));
        Some(Span { file, range })
    }

    /// Whether a file belongs to the standard library.
    #[must_use]
    pub fn is_library(&self, file: FileId) -> bool {
        self.library_files.contains(&file)
    }

    /// The path of the module in a file, such as `std/core/list`, if the file belongs to the standard
    /// library that the program uses. A library that is itself what was compiled has no such files.
    #[must_use]
    pub fn library_module(&self, file: FileId) -> Option<&str> {
        self.module_of(file).filter(|_| self.is_library(file))
    }

    /// The place of the package of a file in the list of all packages, where the program itself comes
    /// first. `None` for the standard library.
    #[must_use]
    pub fn package_of(&self, file: FileId) -> Option<usize> {
        self.packages.get(&file).copied()
    }

    /// The path of the module in a file, such as `ui/page`, as other modules import it.
    #[must_use]
    pub fn module_of(&self, file: FileId) -> Option<&str> {
        self.modules.get(&file).map(String::as_str)
    }

    /// The path of the module that others import a declaration from: that of its file, or an index
    /// that passes it on (MOD-34).
    #[must_use]
    pub fn module_with(&self, item: ItemId) -> Option<&str> {
        let index = self.passed_on.get(&item).map(String::as_str);
        index.or_else(|| self.module_of(item.file))
    }

    pub(crate) fn set_diagnostics(&mut self, found: &[Diagnostics]) {
        let diagnostics = found.iter().flat_map(Diagnostics::iter);
        self.diagnostics = diagnostics.cloned().collect();
        self.sort();
    }

    /// Puts the messages in the order of the code, and leaves out those that say again what one
    /// before them in the file said, and which imports are unused in a file with a mistake: the code that
    /// uses them may still be missing.
    fn sort(&mut self) {
        let mut diagnostics = mem::take(&mut self.diagnostics);
        let of = |diagnostic: &Diagnostic| {
            let report = diagnostic.report();
            let file = match report.location() {
                Location::Text(span) => span.file,
                Location::Node(anchor) => anchor.item.file,
            };
            (file, report.rule())
        };
        let mut unsent = UnorderedSet::default();
        for (file, rule) in diagnostics.iter().map(of) {
            if rule == Some(SpecRule::PRG_20) {
                unsent.insert(file);
            }
        }
        diagnostics.retain(|diagnostic| {
            let (file, rule) = of(diagnostic);
            !self.made.explains(file, rule, &unsent)
        });
        diagnostics.sort_by_cached_key(|diagnostic| self.position(diagnostic));
        let file_of = |diagnostic: &Diagnostic| self.position(diagnostic).map(|(file, _)| file);
        let mut wrong = UnorderedSet::default();
        for diagnostic in &diagnostics {
            if diagnostic.severity() != Severity::Warning {
                wrong.insert(file_of(diagnostic));
            }
        }
        let mut seen = UnorderedSet::default();
        diagnostics.retain(|diagnostic| {
            let report = diagnostic.report();
            let file = file_of(diagnostic);
            if is_unused_import(diagnostic) && wrong.contains(&file) {
                return false;
            }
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

/// Whether a message is a warning about an import that nothing uses.
fn is_unused_import(diagnostic: &Diagnostic) -> bool {
    let mut edits = diagnostic
        .report()
        .fixes()
        .iter()
        .flat_map(|fix| &fix.edits);
    diagnostic.severity() == Severity::Warning
        && edits.any(|edit| matches!(edit, Edit::DropImported(_)))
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

/// Compiles a program. The first package is the program itself, and the others are the packages
/// that it needs.
#[must_use]
pub fn compile_packages(library: &Library, packages: Vec<Package>) -> Compilation {
    compile_with(library, packages, &no_files)
}

/// Compiles a program as [`compile_packages`] does, with a function that reads the files for
/// `std/system/embed` (PRG-54).
#[must_use]
pub fn compile_with(
    library: &Library,
    packages: Vec<Package>,
    packed: &ReadPacked<'_>,
) -> Compilation {
    run(library, packages, packed, Wanted::Program)
}

/// Finds the problems of a program as [`compile_with`] does, for whoever does not run it. Its
/// [`Program`] has all of its own code, but not what it calls of the standard library.
#[must_use]
pub fn check_with(
    library: &Library,
    packages: Vec<Package>,
    packed: &ReadPacked<'_>,
) -> Compilation {
    run(library, packages, packed, Wanted::Problems)
}

/// Compiles a program as [`compile_with`] does, whose code notes where it was (CMD-03):
/// [`Program::points`] says where that is.
#[must_use]
pub fn compile_with_coverage(
    library: &Library,
    packages: Vec<Package>,
    packed: &ReadPacked<'_>,
) -> Compilation {
    run(library, packages, packed, Wanted::Coverage)
}

/// Compiles a program as [`compile_with`] does, in which every variable keeps its name and its value, for a
/// debugger (PRG-76).
#[must_use]
pub fn compile_for_debugger(
    library: &Library,
    packages: Vec<Package>,
    packed: &ReadPacked<'_>,
) -> Compilation {
    run(library, packages, packed, Wanted::Debugger)
}

/// A program that comes without files cannot have packed ones.
pub(crate) fn no_files(_package: usize, _path: &str) -> Result<Vec<u8>, PackedError> {
    Err(PackedError::NoFiles)
}

/// Only reads the files of a package, and gives those that connect both sides of its APIs (PRG-25). They
/// depend on nothing else, so the package need not compile. A mistake in an effect with an `api`, or in
/// the form of a file, is in the diagnostics.
#[must_use]
pub fn connections(package: Package) -> Compilation {
    let symbols = SymbolTable::default();
    let mut compilation = Compilation::default();
    let mut found = Diagnostics::default();
    let sources = package.sources.into_iter().map(Read::file);
    let files = sources.filter_map(|source| {
        let (files, id) = (&mut compilation.files, PackageId::PROGRAM);
        File::new(source, id, files, &symbols, &mut found).ok()
    });
    let files: Vec<_> = files.collect();
    let found_in_files = connections::of_files(&files);
    compilation.connections = found_in_files.made;
    for report in found_in_files.problems {
        found.error(report);
    }
    compilation.set_diagnostics(&[found]);
    compilation
}

/// Finds the problems of a program as [`check_with`] does, and also what is at each place of its code,
/// for an editor.
#[must_use]
pub fn analyze(library: &Library, packages: Vec<Package>) -> Compilation {
    analyze_with(library, packages, &no_files)
}

/// The same as [`analyze`], with a function that reads the files for `std/system/embed`.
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
pub(crate) enum Wanted {
    /// The program and its problems.
    Program,
    /// Only its problems.
    Problems,
    /// The same, with code that notes where the program was.
    Coverage,
    /// The same, with every variable that the code has a name for.
    Debugger,
    /// Its problems, and its [`Index`].
    Index,
}

impl Wanted {
    /// Whether nobody runs the program.
    pub(crate) fn is_only_read(self) -> bool {
        matches!(self, Self::Problems | Self::Index)
    }
}

fn run(
    library: &Library,
    packages: Vec<Package>,
    packed: &ReadPacked<'_>,
    wanted: Wanted,
) -> Compilation {
    let part = library
        .part_for(&packages)
        .filter(|_| wanted != Wanted::Index);
    let packages = read(packages, library.cores());
    // What the part was chosen by can overlook an import, for example one in several lines.
    let part = part.filter(|part| !imports_left_out(&packages, part));
    let part = part.unwrap_or_else(|| library.whole());
    run_with(library, part, packages, packed, wanted)
}

/// Whether one of the packages imports a module that the part of the standard library leaves out.
fn imports_left_out(packages: &[ReadPackage], part: &Part) -> bool {
    let is_left_out = |path: &str| {
        let mut left_out = part.left_out.iter();
        left_out.any(|module| module.module == path)
    };
    let mut files = packages.iter().flat_map(|package| &package.files);
    files.any(|file| file.imports(&is_left_out))
}

/// Compiles a program with a part of the standard library, which has all that the program imports.
fn run_with(
    library: &Library,
    part: &Part,
    packages: Vec<ReadPackage>,
    packed: &ReadPacked<'_>,
    wanted: Wanted,
) -> Compilation {
    let (symbols, files) = (&part.symbols, library.files());
    let mut compilation = Compilation {
        files: files.clone(),
        ..Compilation::default()
    };
    for (file, _) in files.iter() {
        compilation.library_files.insert(file);
    }
    let mut syntax = part.syntax.clone();
    let parsed = part.prepared.as_ref().map(|prepared| {
        let project = parse(
            packages,
            symbols,
            prepared,
            &mut compilation.files,
            &mut syntax,
        );
        (
            prepared,
            project.map(|project| Project {
                packed,
                wanted,
                left_out: &part.left_out,
                ..project
            }),
        )
    });
    let mut found = vec![syntax];
    if let Some((prepared, Ok(mut project))) = parsed {
        let mut old = Diagnostics::default();
        compilation.made = connections::made_files(&project, &mut old);
        found.push(old);
        let mut index = Index::default();
        let wanted = (wanted == Wanted::Index).then_some(&mut index);
        if let Some(compiled) = project.compile(prepared, &mut found, wanted) {
            compilation.program = Some(compiled.program);
            compilation.surface = Some(compiled.surface);
            compilation.apis = compiled.apis;
            compilation.audit = compiled.audit;
            compilation.given = compiled.given;
            compilation.public = compiled.public;
            compilation.effects = compiled.effects;
            compilation.unfinished = compiled.unfinished;
        }
        compilation.add_files(&project);
        if let Some(kept) = &mut index.kept {
            kept.files = project.others;
            kept.symbols = Arc::clone(symbols);
        }
        compilation.index = index;
    }
    compilation.set_diagnostics(&found);
    compilation
}

impl Compilation {
    /// Says which module each file of the project is, and where its declarations are.
    pub(crate) fn add_files(&mut self, project: &Project<'_>) {
        let modules = project.modules();
        for (index, link) in project.packages.iter().enumerate() {
            let files = project.others.iter();
            let files = files.filter(|file| file.package == link.package);
            for file in files {
                self.packages.insert(file.id, index);
            }
        }
        for file in project.files() {
            self.maps.insert(file.id, file.parsed.clone());
            if let Some(added) = file.added {
                self.added.insert(file.id, added);
            }
            let module = modules.path_of(file.id);
            let module = module.unwrap_or_else(|| file.module.clone());
            self.modules.insert(file.id, module);
            for item in &file.tree.items {
                if modules.place_of(item.id) != file.id
                    && let Some(path) = modules.path_to(item.id)
                {
                    self.passed_on.insert(item.id, path);
                }
            }
        }
    }
}

/// A package, and its files after parsing.
struct ReadPackage {
    /// The package, whose files are taken out.
    package: Package,
    files: Vec<Read>,
}

/// Parses the files of the packages. The examples in the comments of one come after its other files.
fn read(packages: Vec<Package>, cores: Cores) -> Vec<ReadPackage> {
    let read = |mut package: Package| {
        let mut files = cores.map(mem::take(&mut package.sources), Read::file);
        files.extend(cores.map(mem::take(&mut package.excerpts), Read::excerpt));
        ReadPackage { package, files }
    };
    packages.into_iter().map(read).collect()
}

/// Finds out what the files of the packages declare. They come after those of the standard library.
fn parse<'program>(
    packages: Vec<ReadPackage>,
    symbols: &'program SymbolTable,
    library: &'program Prepared,
    files: &mut SourceFiles,
    diagnostics: &mut Diagnostics,
) -> Result<Project<'program>, ErrorReported> {
    let mut others = Vec::new();
    let mut links = Vec::new();
    for (index, read) in packages.into_iter().enumerate() {
        let id = PackageId::at(index);
        for file in read.files {
            others.push(File::new(file, id, files, symbols, diagnostics)?);
        }
        let package = read.package;
        links.push(Link {
            package: id,
            name: package.name,
            line: package.line,
            dependencies: package.dependencies,
            layers: package.layers,
            targets: package.targets,
            offers: package.offers,
            is_fetched: package.is_fetched,
        });
    }
    Ok(Project {
        symbols,
        library: &library.files,
        others,
        packages: links,
        packed: &no_files,
        wanted: Wanted::Program,
        left_out: &[],
        looked_at: LookedAt::Program,
    })
}
