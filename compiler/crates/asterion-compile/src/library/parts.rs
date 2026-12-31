//! The steps on all modules of the standard library, or on those that a program can reach.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use asterion_core::InPlace;
use asterion_diag::Diagnostics;
use asterion_resolve::{Import, ItemKind, PackageId};
use asterion_span::{Cores, FileId, SourceFile, SourceFiles, SymbolTable};

use crate::files::{File, Origin, Package, Read, Source, module_path};
use crate::library::indexes::{self, PassedOn};
use crate::library::{LeftOut, files, reached};
use crate::project::Prepared;

/// The module whose names every other module knows.
const PRELUDE: &str = "prelude";

/// The standard library for programs that use it: its modules are parsed, and the names in them are
/// known. The code of a function is checked and turned into Core when a program reaches it, and is kept
/// for the next one, so a caller that compiles several programs makes this once and passes it to each
/// compilation. What a compilation gives never depends on the programs that the same library was used
/// for before.
///
/// A program that is compiled first, with [`Library::for_few`], only gets the modules that it can
/// reach. The others are still there for messages, which can name a module that the program does not
/// import.
pub struct Library {
    /// All of its files, also those that no program needed. Those of a program come after them.
    files: SourceFiles,
    whole: OnceLock<Part>,
    /// What the texts of programs that come later can reach.
    expected: BTreeSet<&'static str>,
    /// The modules that the first program could reach.
    first: OnceLock<(BTreeSet<&'static str>, Part)>,
    /// The processors that compilations with it use.
    cores: Cores,
}

/// Some modules of the standard library after the steps.
pub(crate) struct Part {
    /// Its names, to which each compilation adds those of its program.
    pub(crate) symbols: Arc<SymbolTable>,
    /// The problems that parsing found.
    pub(crate) syntax: Diagnostics,
    /// What the steps made of it, unless it could not be parsed.
    pub(crate) prepared: Option<Prepared>,
    /// The other modules.
    pub(crate) left_out: Vec<LeftOut>,
    /// What its indexes pass on, once somebody asked for the place of a name.
    indexes: OnceLock<PassedOn>,
}

impl Library {
    /// The library for many programs, or for an editor: it reads all modules now.
    #[must_use]
    pub fn new() -> Self {
        let library = Self::for_few();
        library.whole();
        library
    }

    /// The library for one program or a few: it reads the modules that a program can reach.
    #[must_use]
    pub fn for_few() -> Self {
        Self::reading(BTreeSet::new())
    }

    /// The same for several programs with these texts: it reads once what any of them can reach. Without it, the second program that needs another module would get all of them.
    #[must_use]
    pub fn for_texts<'text>(texts: impl Iterator<Item = &'text str>) -> Self {
        Self::reading(reached::reached(texts))
    }

    /// The library that reads these modules with those that the first program can reach.
    fn reading(expected: BTreeSet<&'static str>) -> Self {
        let mut added = SourceFiles::default();
        for (module, text) in files::library() {
            added.add(files::library_path(module), text);
        }
        Self {
            files: added,
            whole: OnceLock::new(),
            expected,
            first: OnceLock::new(),
            cores: Cores::ONE,
        }
    }

    /// The same for compilations that use so many processors. A new library uses one.
    #[must_use]
    pub fn on(self, cores: Cores) -> Self {
        Self { cores, ..self }
    }

    pub(crate) fn cores(&self) -> Cores {
        self.cores
    }

    /// The library in other files than those that the compiler brings: one that is being changed, or
    /// that of another version. The module of each file is its whole path, such as `prelude` or
    /// `std/core/list`.
    #[must_use]
    pub fn of(mut sources: Vec<Source>) -> Self {
        // The prelude is the first file of every library.
        sources.sort_by_key(|source| source.module != PRELUDE);
        let mut files = SourceFiles::default();
        for source in sources {
            files.add(path_of(&source), source.text);
        }
        let library = Self {
            files,
            whole: OnceLock::new(),
            expected: BTreeSet::new(),
            first: OnceLock::new(),
            cores: Cores::ONE,
        };
        library.whole();
        library
    }

    /// The Core of all of its modules after every step. A program only has what it reaches of it.
    #[must_use]
    pub fn core(&self) -> Option<InPlace> {
        Some(self.whole().prepared.as_ref()?.core())
    }

    pub(crate) fn files(&self) -> &SourceFiles {
        &self.files
    }

    /// What the steps make of all modules.
    pub(crate) fn whole(&self) -> &Part {
        self.whole.get_or_init(|| self.part(&|_| true))
    }

    /// What the steps make of the modules that the packages can reach. `None` if there is no reason
    /// to leave a module out, because all of them are ready, or another part is.
    pub(crate) fn part_for(&self, packages: &[Package]) -> Option<&Part> {
        if self.whole.get().is_some() {
            return None;
        }
        let sources = packages.iter().flat_map(|package| &package.sources);
        let reached = reached::reached(sources.map(|source| source.text.as_str()));
        let (modules, part) = self.first.get_or_init(|| {
            let modules: BTreeSet<_> = reached.union(&self.expected).copied().collect();
            let part = self.part(&|module| modules.contains(module));
            (modules, part)
        });
        reached.is_subset(modules).then_some(part)
    }

    /// Reads the modules that are wanted.
    fn part(&self, is_wanted: &dyn Fn(&str) -> bool) -> Part {
        let symbols = Arc::new(SymbolTable::default());
        let mut syntax = Diagnostics::default();
        let ids = self.files.iter().map(|(id, _)| id);
        // Only the library that the compiler brings has modules that are left out.
        let left_out = ids.zip(files::library());
        let left_out = left_out.filter(|(_, (module, _))| !is_wanted(module));
        let left_out = left_out.map(|(id, (module, text))| LeftOut::new(id, module, text));
        let modules = self.files.iter();
        let modules = modules.filter(|(_, file)| is_wanted(module_in(file)));
        let read = self.cores.map(modules.collect(), |(id, file)| {
            let source = Source {
                path: file.path().to_owned(),
                module: module_in(file).to_owned(),
                text: file.text().to_owned(),
                origin: Origin::Source,
            };
            (id, Read::file(source))
        });
        let read = read.into_iter();
        let parsed =
            read.map(|(id, read)| File::added(read, PackageId::LIBRARY, id, &symbols, &mut syntax));
        let parsed: Option<Vec<File>> = parsed.map(Result::ok).collect();
        let prepared = parsed.and_then(|files| {
            let mut files = files.into_iter();
            let prelude = files.next().filter(|file| file.module == PRELUDE)?;
            Some(Prepared::new(
                Arc::clone(&symbols),
                prelude,
                files.collect(),
            ))
        });
        Part {
            symbols,
            syntax,
            prepared,
            left_out: left_out.collect(),
            indexes: OnceLock::new(),
        }
    }

    /// What the steps made of all of it, unless it could not be parsed.
    pub(crate) fn prepared(&self) -> Option<&Prepared> {
        self.whole().prepared.as_ref()
    }

    /// The module of the standard library in a file, such as `std/core/list` or `prelude`, if the file
    /// is one of its files.
    #[must_use]
    pub fn module_of(&self, file: FileId) -> Option<&str> {
        let mut files = self.files.iter();
        let (_, found) = files.find(|(id, _)| *id == file)?;
        Some(module_in(found))
    }

    /// Whether a module of the library declares a name, or passes it on, for whomever.
    /// `Effect.operation` names an operation of an effect, `Trait.function` a function of a trait, and `prelude` is the prelude.
    #[must_use]
    pub fn has(&self, module: &str, name: &str) -> bool {
        let Some(prepared) = self.prepared() else {
            return false;
        };
        let find = |name: &str| self.whole().symbols.find(name);
        let mut files = prepared.files.iter();
        let Some(file) = files.find(|file| file.module == module) else {
            return false;
        };
        let (owner, operation) = match name.split_once('.') {
            Some((owner, operation)) => (find(owner), Some(find(operation))),
            None => (find(name), None),
        };
        let Some(owner) = owner else { return false };
        if let Some(item) = file.tree.named(owner) {
            return match (operation, &item.kind) {
                (None, _) => true,
                (Some(Some(operation)), ItemKind::Effect(all)) => all.contains(&operation),
                (Some(_), ItemKind::Trait) => {
                    find(name).is_some_and(|name| file.tree.named(name).is_some())
                }
                (Some(_), _) => false,
            };
        }
        let mut passing = file.tree.imports.iter();
        let is_it = |import: &&Import| {
            let mut names = import.names.iter();
            (import.passes_on() || module == PRELUDE) && names.any(|known| known.name == owner)
        };
        let import = passing.find(is_it);
        import.is_some_and(|import| self.has(&import.path, name))
    }

    /// Whether the library has a module with this path.
    #[must_use]
    pub fn has_module(&self, module: &str) -> bool {
        self.files.iter().any(|(_, file)| module_in(file) == module)
    }

    /// The module of the standard library that programs import the declaration `name` of a file
    /// from: that of the file, or the index that passes it on (MOD-34).
    #[must_use]
    pub fn place_of(&self, file: FileId, name: &str) -> Option<&str> {
        let own = self.module_of(file)?;
        // The index that passes on a name of a module is there whenever the module is.
        let first = || self.first.get().map(|(_, part)| part);
        let part = self.whole.get().or_else(first);
        let part = part.unwrap_or_else(|| self.whole());
        let indexes = part.indexes.get_or_init(|| {
            let files = part.prepared.iter();
            let files = files.flat_map(|prepared| prepared.files.iter());
            indexes::all(files, &part.symbols)
        });
        Some(indexes::place_of(indexes, own, name))
    }
}

impl Default for Library {
    fn default() -> Self {
        Self::new()
    }
}

/// The path of the file of a module, which messages show.
pub(super) fn path_of(source: &Source) -> String {
    let path = source.path.replace('\\', "/");
    if module_path::is_module_of_folder(&path, source.module.trim_start_matches("std/")) {
        format!("{}/lib.ast", source.module)
    } else {
        format!("{}.ast", source.module)
    }
}

/// The module of a file of the library, such as `std/core/list`.
pub(super) fn module_in(file: &SourceFile) -> &str {
    let path = file.path().strip_suffix(".ast").unwrap_or(file.path());
    path.strip_suffix("/lib").unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::Library;
    use crate::compilation;
    use crate::files::{Origin, Package, Source};

    fn source(text: &str) -> Source {
        Source {
            path: "main.ast".to_owned(),
            module: "main".to_owned(),
            text: text.to_owned(),
            origin: Origin::Source,
        }
    }

    fn has_all_after(text: &str) -> bool {
        let library = Library::for_few();
        let _said = crate::compile(&library, [source(text)]);
        library.whole.get().is_some()
    }

    // [MOD-31]
    #[test]
    fn a_mistake_does_not_prepare_the_whole_library() {
        let mistakes = [
            "fn wrong() -> i32 { true }",
            "fn wrong() -> i32 { unknown }",
            "fn wrong() -> String { files.read_text(\"a\") }",
            "import std/filez (Files)",
            "fn wrong( { }",
        ];
        for mistake in mistakes {
            assert!(!has_all_after(mistake), "{mistake}");
        }
        // Only an import that is written in an unusual way needs all modules.
        assert!(has_all_after("import std / system / paths"));
    }

    /// How many functions of the library were turned into Core for a program, of how many in the modules
    /// that it reaches.
    fn looked_at(text: &str) -> (usize, usize) {
        let library = Library::for_few();
        let compiled = crate::compile(&library, [source(text)]);
        assert!(compiled.program.is_some());
        let (_, part) = library.first.get().unwrap();
        part.prepared.as_ref().unwrap().count()
    }

    // [EXP-39]
    #[test]
    fn a_trait_with_a_function_that_the_library_has_as_well_costs_nothing() {
        let main = "fn main() { print_line(\"hello\") }";
        let own = "pub trait Cmp {\n  fn compare(self, other: Self) -> i32\n}\n\n\
                   impl Cmp for i32 {\n  fn compare(self, other: i32) -> i32 { self - other }\n}\n";
        assert_eq!(looked_at(&format!("{own}\n{main}")), looked_at(main));
    }

    // [CMD-01]
    #[test]
    fn a_program_that_nobody_runs_needs_only_what_changes_arrays_again_and_again() {
        let count = |text: &str| {
            let library = Library::for_few();
            let packages = vec![Package {
                sources: vec![source(text)],
                ..Package::default()
            }];
            let checked = crate::check_with(&library, packages, &compilation::no_files);
            assert!(checked.program.is_some());
            let (_, part) = library.first.get().unwrap();
            part.prepared.as_ref().unwrap().count().0
        };
        assert_eq!(count("fn main() { print_line(\"hello\") }"), 0);
        let pushed = "fn main() {\n  let mut all: Array[i32] = []\n\
                      for i in 0..3 { all = all.push(i) }\n  print_line(all.debug())\n}";
        assert!(count(pushed) > 0);
    }

    // [PAT-02]
    #[test]
    fn a_program_checks_only_what_it_reaches_of_the_library() {
        let hello = r#"fn main() { print_line("hello") }"#;
        let (reached, all) = looked_at(hello);
        assert!(reached * 10 < all, "{reached} of {all}");
        // What it does not call costs nothing.
        let page = "import std/web/page\n\nfn main() { print_line(\"hello\") }";
        let (with_import, _) = looked_at(page);
        assert!(
            with_import < reached * 2,
            "{with_import} instead of {reached}"
        );
    }
}
