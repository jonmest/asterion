//! A file that is changed.

use std::cell::RefCell;
use std::collections::BTreeMap;

use asterion_compile::{Compilation, Library, Use};
use asterion_span::{FileId, SourceFile, Span, TextSize};
use asterion_syntax::SyntaxNode;

use crate::declared::{self, Declared, What};
use crate::edits::Changes;
use crate::new_library::NewLibrary;
use crate::rewrite::imports::{self, Needs};
use crate::table::Table;

/// What the names become.
#[derive(Clone, Copy)]
pub(crate) struct Renaming<'data> {
    /// The library that the programs are written for.
    pub(crate) old: &'data Library,
    pub(crate) table: &'data Table,
    pub(crate) new: &'data NewLibrary,
    pub(crate) trees: &'data Trees,
}

/// The files of the old library that names led to, which are read once for all programs.
#[derive(Debug, Default)]
pub(crate) struct Trees {
    files: RefCell<BTreeMap<Read, SyntaxNode>>,
}

/// A file that was read. Two tests can each have a small library of their own, with the same paths.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Read {
    path: String,
    text: String,
}

impl Trees {
    pub(super) fn of(&self, file: &SourceFile) -> SyntaxNode {
        let mut files = self.files.borrow_mut();
        let read = || asterion_syntax::parse(file.text()).syntax();
        let key = Read {
            path: file.path().to_owned(),
            text: file.text().to_owned(),
        };
        files.entry(key).or_insert_with(read).clone()
    }
}

/// A file that is changed.
pub(super) struct File<'data> {
    pub(super) renaming: Renaming<'data>,
    compilation: &'data Compilation,
    pub(super) id: FileId,
    pub(super) tree: SyntaxNode,
    /// All names in it, by their place.
    pub(super) uses: Vec<Use>,
    /// What the name at each place stands for.
    pub(super) places: BTreeMap<TextSize, Span>,
    /// The words that imports give to modules of the library, which are old here.
    pub(super) words: BTreeMap<String, String>,
    /// The words that code writes for new modules, because an import gave them to the old ones.
    pub(super) aliases: BTreeMap<String, String>,
}

/// The changes of one file of a program, or of the library itself.
pub(crate) fn changes(renaming: Renaming<'_>, compilation: &Compilation, id: FileId) -> Changes {
    let mut uses = compilation.uses_in(renaming.old, id);
    uses.sort_by_key(|found| (found.range.start(), found.is_second()));
    let places = uses.iter().rev();
    let places = places.map(|found| (found.range.start(), found.place));
    let tree = asterion_syntax::parse(compilation.files[id].text()).syntax();
    let mut words = BTreeMap::new();
    let mut aliases = BTreeMap::new();
    let mut given = imports::all(&tree);
    given.retain(|import| import.has_alias);
    for import in given {
        if let Some(new) = renaming.table.only_of(&import.path) {
            aliases.insert(new.to_owned(), import.word.clone());
        }
        words.insert(import.word, import.path);
    }
    let file = File {
        places: places.collect(),
        renaming,
        compilation,
        id,
        tree,
        uses,
        words,
        aliases,
    };
    let mut changes = Changes::default();
    let mut needs = Needs::default();
    file.change_names(&mut changes, &mut needs);
    file.change_imports(&mut changes, &needs);
    changes
}

impl File<'_> {
    pub(super) fn text(&self) -> &str {
        self.compilation.files[self.id].text()
    }

    /// The declaration of the library at a place.
    pub(super) fn declared(&self, place: Span) -> Option<Declared> {
        let module = self.compilation.module_of(place.file)?;
        let is_library = self.compilation.is_library(place.file) || module.starts_with("std/");
        if !is_library && module != "prelude" {
            return None;
        }
        let module = module.trim_end_matches("/lib").to_owned();
        if place.range.is_empty() {
            return Some(Declared {
                name: module.rsplit('/').next()?.to_owned(),
                module,
                what: What::Module,
            });
        }
        let file = self.renaming.trees.of(&self.compilation.files[place.file]);
        let token = file.token_at_offset(place.range.start()).right_biased()?;
        declared::declared(&module, &token)
    }
}
