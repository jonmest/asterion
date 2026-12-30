//! The modules of the standard library after parsing.

use std::iter;

use asterion_span::{FileId, UnorderedMap};

use crate::files::File;

/// The files of the standard library.
pub(crate) struct LibraryFiles {
    pub(crate) prelude: File,
    /// The other modules.
    pub(crate) modules: Vec<File>,
    /// Which of the modules each file is.
    positions: UnorderedMap<FileId, usize>,
}

impl LibraryFiles {
    pub(crate) fn new(prelude: File, modules: Vec<File>) -> Self {
        let mut positions = UnorderedMap::default();
        for (position, file) in modules.iter().enumerate() {
            positions.insert(file.id, position);
        }
        Self {
            prelude,
            modules,
            positions,
        }
    }

    /// All of them, the prelude first.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &File> + Clone {
        iter::once(&self.prelude).chain(&self.modules)
    }

    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut File> {
        iter::once(&mut self.prelude).chain(&mut self.modules)
    }

    /// The file with this number, if it is one of the library.
    pub(crate) fn find(&self, id: FileId) -> Option<&File> {
        if id == self.prelude.id {
            return Some(&self.prelude);
        }
        self.modules.get(*self.positions.get(&id)?)
    }
}
