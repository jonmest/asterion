//! What the compilations of one command share.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use asterion_compile::Library;
use asterion_diag::Diagnostic;
use asterion_render::Sources;

use crate::disk;
use crate::packages::workspace;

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
            library: Library::for_few().on(disk::cores()),
            shown: RefCell::default(),
        }
    }

    /// For a command about all programs at `path`, such as the parts of an app. What cannot be read
    /// is left out here, because each program says so itself when its turn comes.
    pub(crate) fn at(path: &Path) -> Self {
        let programs = workspace::programs(path).unwrap_or_default();
        Self::for_programs(&programs)
    }

    /// For the packages that a command already found.
    pub(crate) fn for_programs(programs: &[PathBuf]) -> Self {
        if programs.len() < 2 {
            return Self::new();
        }
        let files = programs.iter();
        let files = files.filter_map(|program| disk::source_files(&program.join("src")).ok());
        let texts = files.flatten().filter_map(|file| disk::read(&file).ok());
        let texts = texts.filter_map(|text| String::from_utf8(text).ok());
        let texts: Vec<String> = texts.collect();
        let texts = texts.iter().map(String::as_str);
        Self {
            library: Library::for_texts(texts).on(disk::cores()),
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
