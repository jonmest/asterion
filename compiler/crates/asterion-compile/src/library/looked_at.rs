//! The standard library as the code that somebody looks at or changes, instead of a part of a
//! program (PKG-24).
//!
//! The steps on all of it take too long to run after each letter. A file that changed is
//! compiled as a program is, with what the steps found out about the others. That is right for
//! the changed file as long as the declarations of the others are the same, and for the others as
//! long as its own are: the inside of a function never matters to others (PAT-02).

use std::collections::{BTreeMap, BTreeSet};
use std::slice;
use std::sync::Arc;

use asterion_diag::Diagnostics;
use asterion_resolve::PackageId;
use asterion_span::{FileId, SymbolTable, UnorderedSet};
use asterion_syntax::ast::{AstNode, SourceFile};

use super::parts::{self, Library, Part};
use crate::compilation::{self, Compilation, Wanted};
use crate::files::{File, Read, Source};
use crate::project::{self, Index, LookedAt, Project, outside};

/// How the files of a library differ from what the steps ran on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LibraryChange {
    /// Nothing is different.
    Nothing,
    /// Only code inside of functions, comments, or files that cannot be parsed now.
    Inside,
    /// Declarations, so what the steps found out about other files can be wrong.
    Declarations,
    /// There are other files.
    Files,
}

/// The files that get an [`Index`].
#[derive(Clone, Copy)]
pub enum Indexed<'wanted> {
    /// All of them, for a question about the whole library.
    All,
    /// Those with these paths, and those that changed.
    These(&'wanted BTreeSet<String>),
    /// None. This is for the check of the whole library, which also says what takes the Core of all of it.
    Nothing,
}

impl Library {
    /// How `sources` differ from this library.
    #[must_use]
    pub fn compare(&self, sources: &[Source]) -> LibraryChange {
        let modules = sources.iter().map(|source| (&*source.module, source));
        let modules: BTreeMap<&str, &Source> = modules.collect();
        if modules.len() != self.files().iter().count() {
            return LibraryChange::Files;
        }
        let mut change = LibraryChange::Nothing;
        for (_, file) in self.files().iter() {
            let Some(source) = modules.get(parts::module_in(file)) else {
                return LibraryChange::Files;
            };
            if source.text != file.text() {
                change = change.max(compare_texts(file.text(), &source.text));
            }
        }
        change
    }

    /// Compiles `sources`, the files of a library, and finds out what is at each place of the code.
    /// The steps run only on those that differ from this library. If declarations differ, what is
    /// said about the other files is about those of this library. `None` if there are other files.
    #[must_use]
    pub fn analyze(&self, sources: Vec<Source>, indexed: Indexed<'_>) -> Option<Compilation> {
        let part = self.whole();
        let prepared = part.prepared.as_ref()?;
        let symbols = Arc::clone(&part.symbols);
        let mut compilation = Compilation::default();
        let Changed {
            files,
            looked_at,
            syntax,
        } = self.changed(sources, indexed, &symbols, &mut compilation)?;
        let wanted = match indexed {
            Indexed::All | Indexed::These(_) => Wanted::Index,
            Indexed::Nothing => Wanted::Problems,
        };
        let mut project = Project {
            symbols: &symbols,
            library: &prepared.files,
            others: files,
            packages: Vec::new(),
            packed: &compilation::no_files,
            wanted,
            left_out: &[],
            looked_at: LookedAt::Library(looked_at),
        };
        let mut found = syntax_of_others(part, &project.others);
        found.push(syntax);
        let mut index = Index::default();
        project.compile(prepared, &mut found, Some(&mut index));
        compilation.add_files(&project);
        if let Some(kept) = &mut index.kept {
            kept.files = project.others;
            kept.symbols = symbols;
        }
        compilation.index = index;
        compilation.set_diagnostics(&found);
        Some(compilation)
    }

    /// Adds all files to `compilation`, with the numbers that they have here, and parses those that
    /// changed.
    fn changed(
        &self,
        sources: Vec<Source>,
        indexed: Indexed<'_>,
        symbols: &SymbolTable,
        compilation: &mut Compilation,
    ) -> Option<Changed> {
        let modules = sources.into_iter();
        let modules = modules.map(|source| (source.module.clone(), source));
        let mut modules: BTreeMap<String, Source> = modules.collect();
        let mut changed = Changed::default();
        for (id, file) in self.files().iter() {
            let source = modules.remove(parts::module_in(file))?;
            let path = source.path.clone();
            compilation.files.add(path.clone(), source.text.clone());
            let is_changed = source.text != file.text();
            let is_wanted = match indexed {
                Indexed::All => true,
                Indexed::These(paths) => paths.contains(&path),
                Indexed::Nothing => false,
            };
            if is_changed || is_wanted {
                changed.looked_at.push(id);
            }
            if is_changed {
                let read = Read {
                    source: Source {
                        path: parts::path_of(&source),
                        ..source
                    },
                    added: None,
                };
                let syntax = &mut changed.syntax;
                let parsed = File::parse_added(read, PackageId::LIBRARY, id, symbols, syntax);
                changed.files.push(parsed.ok()?);
            }
        }
        modules.is_empty().then_some(changed)
    }
}

/// The same for the texts of one file.
fn compare_texts(earlier: &str, now: &str) -> LibraryChange {
    let now = asterion_syntax::parse(now);
    if !now.errors().is_empty() {
        return LibraryChange::Inside;
    }
    let earlier = asterion_syntax::parse(earlier);
    let declared = |syntax| SourceFile::cast(syntax).map(|file| outside::declarations(&file));
    if declared(earlier.syntax()) == declared(now.syntax()) {
        LibraryChange::Inside
    } else {
        LibraryChange::Declarations
    }
}

/// The files of a library that are compiled again.
#[derive(Default)]
struct Changed {
    files: Vec<File>,
    /// Those that get an index.
    looked_at: Vec<FileId>,
    syntax: Diagnostics,
}

/// What parsing found in the files that did not change.
fn syntax_of_others(part: &Part, changed: &[File]) -> Vec<Diagnostics> {
    let mut files = UnorderedSet::default();
    for file in changed {
        files.insert(file.id);
    }
    project::without(slice::from_ref(&part.syntax), &files)
}
