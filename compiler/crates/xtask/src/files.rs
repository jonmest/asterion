//! Finding, reading, and writing files of the repository.

#![expect(
    clippy::disallowed_methods,
    reason = "the only module of xtask that touches files"
)]

use std::fs;
use std::path::{Path, PathBuf};

use crate::Result;

/// The repository that `xtask` was built from.
pub(crate) struct Repository {
    root: PathBuf,
}

/// A text file and its path from the repository root.
pub(crate) struct TextFile {
    /// The path, with `/` on every system.
    pub(crate) path: String,
    /// The content.
    pub(crate) text: String,
}

impl Repository {
    /// Finds the root, three folders above this crate.
    pub(crate) fn find() -> Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3);
        Ok(Self {
            root: root.ok_or("xtask is not inside the repository")?.to_owned(),
        })
    }

    /// The absolute path of a file or folder.
    pub(crate) fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// Reads a file.
    pub(crate) fn read(&self, relative: &str) -> Result<String> {
        let text = fs::read_to_string(self.path(relative));
        text.map_err(|error| format!("{relative}: {error}").into())
    }

    /// Writes a file.
    pub(crate) fn write(&self, relative: &str, text: &str) -> Result<()> {
        fs::write(self.path(relative), text).map_err(|error| format!("{relative}: {error}").into())
    }

    /// All files below `folder` with this extension, sorted by path. Build output is skipped, and
    /// a folder that does not exist yet has no files.
    pub(crate) fn files(&self, folder: &str, extension: &str) -> Result<Vec<TextFile>> {
        let mut found = Vec::new();
        if self.path(folder).is_dir() {
            self.collect(folder, extension, &mut found)?;
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(found)
    }

    fn collect(&self, folder: &str, extension: &str, found: &mut Vec<TextFile>) -> Result<()> {
        for entry in fs::read_dir(self.path(folder))? {
            let entry = entry?;
            let name = entry.file_name();
            let path = format!("{folder}/{}", name.to_string_lossy());
            if entry.file_type()?.is_dir() {
                if name != "target" {
                    self.collect(&path, extension, found)?;
                }
            } else if Path::new(&name)
                .extension()
                .is_some_and(|end| end == extension)
            {
                let text = self.read(&path)?;
                found.push(TextFile { path, text });
            }
        }
        Ok(())
    }

    /// All Rust source files of the compiler.
    pub(crate) fn rust_files(&self) -> Result<Vec<TextFile>> {
        self.files("compiler/crates", "rs")
    }
}

/// Whether `xtask codegen` wrote this file.
pub(crate) fn is_generated(path: &str) -> bool {
    path.ends_with("/generated.rs")
}
