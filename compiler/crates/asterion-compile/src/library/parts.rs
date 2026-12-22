//! The steps on all modules of the standard library, or on those that a program can reach.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use asterion_diag::Diagnostics;
use asterion_resolve::PackageId;
use asterion_span::{FileId, SourceFiles, SymbolTable};

use crate::files::{File, Origin, Package, Read, Source};
use crate::library::files;
use crate::project::Prepared;

/// The standard library after every step that does not depend on the program that uses it: parsed,
/// with its names resolved, checked, and turned into Core. These steps take most of the time that
/// a small program needs, so a caller that compiles several programs makes this once and passes it
/// to each compilation. What a compilation gives never depends on the programs that the same
/// library was used for before.
///
/// A program that is compiled first, with [`Library::for_few`], only gets the modules that it can
/// reach. If there is anything to say about it, it is compiled again with all of them, because a
/// message can name a module that the program does not import.
pub struct Library {
    /// All of its files, also those that no program needed. Those of a program come after them.
    files: SourceFiles,
    whole: OnceLock<Part>,
    /// The modules that the first program could reach, and what the steps made of them.
    first: OnceLock<(BTreeSet<&'static str>, Part)>,
}

/// Some modules of the standard library after the steps.
pub(crate) struct Part {
    /// Its names. Each compilation adds those of its program to a copy.
    pub(crate) symbols: SymbolTable,
    /// The problems that parsing found.
    pub(crate) syntax: Diagnostics,
    /// What the steps made of it, unless it could not be parsed.
    pub(crate) prepared: Option<Prepared>,
}

impl Library {
    /// The library for many programs, or for an editor: the steps run on all of it now.
    #[must_use]
    pub fn new() -> Self {
        let library = Self::for_few();
        library.whole();
        library
    }

    /// The library for one program or a few: the steps run on what a program can reach.
    #[must_use]
    pub fn for_few() -> Self {
        let mut added = SourceFiles::default();
        for (module, text) in files::library() {
            added.add(path_of(module), text);
        }
        Self {
            files: added,
            whole: OnceLock::new(),
            first: OnceLock::new(),
        }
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
        let reached = files::reached(sources.map(|source| source.text.as_str()));
        let (modules, part) = self.first.get_or_init(|| {
            let part = self.part(&|module| reached.contains(module));
            (reached.clone(), part)
        });
        reached.is_subset(modules).then_some(part)
    }

    /// Runs the steps on the modules that are wanted.
    fn part(&self, is_wanted: &dyn Fn(&str) -> bool) -> Part {
        let symbols = SymbolTable::default();
        let mut syntax = Diagnostics::default();
        let ids = self.files.iter().map(|(id, _)| id);
        let modules = ids.zip(files::library());
        let modules = modules.filter(|(_, (module, _))| is_wanted(module));
        let parsed = modules.map(|(id, (module, text))| {
            let source = Source {
                path: path_of(module),
                module: module.to_owned(),
                text: text.to_owned(),
                origin: Origin::Source,
            };
            let read = Read {
                source,
                added: None,
            };
            File::parse_added(read, PackageId::LIBRARY, id, &symbols, &mut syntax)
        });
        let parsed: Option<Vec<File>> = parsed.map(Result::ok).collect();
        let prepared = parsed.and_then(|files| {
            let mut files = files.into_iter();
            let prelude = files.next()?;
            Some(Prepared::new(&symbols, prelude, files.collect()))
        });
        Part {
            symbols,
            syntax,
            prepared,
        }
    }

    /// What the steps made of all of it, unless it could not be parsed.
    pub(crate) fn prepared(&self) -> Option<&Prepared> {
        self.whole().prepared.as_ref()
    }

    /// The module of the standard library in a file, such as `std/list` or `prelude`, if the file
    /// is one of its files.
    #[must_use]
    pub fn module_of(&self, file: FileId) -> Option<&str> {
        let mut files = self.files.iter();
        let (_, found) = files.find(|(id, _)| *id == file)?;
        found.path().strip_suffix(".ast")
    }
}

impl Default for Library {
    fn default() -> Self {
        Self::new()
    }
}

/// The path of the file of a module, which messages show.
fn path_of(module: &str) -> String {
    format!("{module}.ast")
}
