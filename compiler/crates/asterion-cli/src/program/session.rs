//! What the compilations of one command share.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use asterion_compile::Library;
use asterion_diag::Diagnostic;
use asterion_render::Sources;

use crate::disk;

/// A message that was shown.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Shown {
    path: PathBuf,
    /// Where it starts in the file.
    start: u32,
    text: String,
}

/// The standard library, and the messages that were shown already: packages of a workspace use each
/// other, and a mistake in one of them is said once.
pub(crate) struct Session {
    library: Library,
    shown: RefCell<BTreeSet<Shown>>,
}

impl Session {
    pub(crate) fn new() -> Self {
        Self {
            library: Library::for_few(),
            shown: RefCell::default(),
        }
    }

    /// Whether this message was not shown before. It then counts as shown.
    pub(crate) fn is_new(&self, diagnostic: &Diagnostic, sources: &Sources<'_>) -> bool {
        let report = diagnostic.report();
        let Some(span) = sources.span(report.location()) else {
            return true;
        };
        let path = Path::new(sources.files[span.file].path());
        // The files of the standard library are not on the disk.
        let path = disk::full_path(path).unwrap_or_else(|_| path.to_owned());
        self.shown.borrow_mut().insert(Shown {
            path,
            start: u32::from(span.range.start()),
            text: report.message().to_owned(),
        })
    }

    /// Lets every message be shown again, before the same packages are compiled once more.
    pub(crate) fn start_again(&self) {
        self.shown.borrow_mut().clear();
    }
}

impl Deref for Session {
    type Target = Library;

    fn deref(&self) -> &Library {
        &self.library
    }
}
