//! The standard library when it is open itself: the one that somebody works on, or a copy that
//! somebody reads.
//!
//! The steps on all of its files take too long to run after each letter. So what they found out is
//! kept, and only changed files are compiled with it. After a declaration changed, they run again
//! once the editor waits for nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use asterion_compile::{Indexed, Library, LibraryChange, Source};

use crate::host::Host;
use crate::workspace::analyses::Compiled;
use crate::workspace::{Around, Publication, Workspace};

/// How much of a standard library is looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Depth {
    /// The files that changed and those that are open, which is fast.
    Changed,
    /// All files as they are now.
    Whole,
}

/// The standard libraries that are open, by their folder.
#[derive(Default)]
pub(super) struct Libraries {
    /// What the steps found out about each. `None` stands for the library of the server, which has
    /// the same declarations. One that was closed stays until another one is opened, as an editor
    /// can close a file before it opens the next one.
    known: BTreeMap<PathBuf, Option<Rc<Library>>>,
    /// Those in which files that did not change have to be checked again, with a file of each.
    behind: BTreeMap<PathBuf, PathBuf>,
}

impl Libraries {
    /// Notes what was found out about the library at `root` for its file at `path`. `open` are the
    /// folders with files that are open.
    pub(super) fn keep(&mut self, path: &Path, compiled: &Compiled, open: &BTreeSet<&PathBuf>) {
        let root = &compiled.root;
        self.known.retain(|other, _| open.contains(other));
        self.known.insert(root.clone(), compiled.library.clone());
        if compiled.is_behind {
            self.behind.insert(root.clone(), path.to_owned());
        } else {
            self.behind.remove(root);
        }
    }

    /// Notes that no file of the library at `root` is open any more.
    pub(super) fn close(&mut self, root: &Path) {
        self.behind.remove(root);
    }
}

impl Workspace {
    /// Compiles the files of the library at `root`. `brought` is the library of the server, which
    /// often is the same one.
    pub(super) fn analyze_library(
        &self,
        root: &Path,
        sources: Vec<Source>,
        depth: Depth,
        brought: &Library,
    ) -> Compiled {
        let known = self.libraries.known.get(root);
        let earlier = known.and_then(Option::as_ref);
        let change = earlier.map_or(brought, |own| own).compare(&sources);
        // Only what was found out about this library can be a little behind it.
        let is_enough = known.is_some() && depth == Depth::Changed;
        let library = match change {
            LibraryChange::Nothing | LibraryChange::Inside => earlier.cloned(),
            LibraryChange::Declarations if is_enough => earlier.cloned(),
            LibraryChange::Declarations | LibraryChange::Files => {
                Some(Rc::new(Library::of(sources.clone())))
            }
        };
        let open = self.open_paths();
        let open = open.map(|path| path.to_string_lossy().into_owned());
        let open: BTreeSet<String> = open.collect();
        let indexed = match depth {
            Depth::Changed => Indexed::These(&open),
            Depth::Whole => Indexed::All,
        };
        let compilation = library
            .as_deref()
            .unwrap_or(brought)
            .analyze(sources, indexed);
        Compiled {
            compilation: compilation.unwrap_or_default(),
            library,
            root: root.to_owned(),
            is_behind: is_enough && change == LibraryChange::Declarations,
            ..Compiled::default()
        }
    }

    /// Whether a library waits for a check of all its files.
    pub(crate) fn is_behind(&self) -> bool {
        !self.libraries.behind.is_empty()
    }

    /// Checks all files of a library whose declarations changed, and says which files have which
    /// diagnostics now.
    pub(crate) fn check_library(&mut self, around: &mut Around<'_, impl Host>) -> Vec<Publication> {
        match self.libraries.behind.pop_first() {
            Some((_, path)) => self.check(&path, Depth::Whole, around),
            None => Vec::new(),
        }
    }
}
