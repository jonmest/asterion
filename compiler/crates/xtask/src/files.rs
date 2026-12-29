//! Finding, reading, and writing files of the repository.

#![expect(
    clippy::disallowed_methods,
    reason = "the only module of xtask that touches files"
)]

use std::fs;
use std::path::{Path, PathBuf};

use crate::Result;

/// The folders whose Rust files the file checks (WS-14, STD-21, STD-24, GRD-18) look at: the crates
/// of the compiler, and the runtime library of the native target with its crates (decision 0030).
const RUST_FOLDERS: [&str; 2] = ["compiler/crates", "compiler/runtime"];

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

/// A file of any kind.
pub(crate) struct AnyFile {
    /// Its path from the folder that was looked at, with `/` on every system.
    pub(crate) name: String,
    /// The content.
    pub(crate) bytes: Vec<u8>,
}

impl Repository {
    /// Finds the root, three folders above this crate.
    pub(crate) fn find() -> Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3);
        Ok(Self {
            root: root.ok_or("xtask is not inside the repository")?.to_owned(),
        })
    }

    /// Any other folder, whose files are read in the same way.
    #[cfg(feature = "rename")]
    pub(crate) fn at(folder: &Path) -> Self {
        Self {
            root: folder.to_owned(),
        }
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
        self.files_named(folder, &|name| {
            let name = Path::new(name);
            name.extension().is_some_and(|end| end == extension)
        })
    }

    /// The same for the files whose names are wanted.
    pub(crate) fn files_named(
        &self,
        folder: &str,
        is_wanted: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<TextFile>> {
        let mut found = Vec::new();
        if self.path(folder).is_dir() {
            self.collect(folder, is_wanted, &mut found)?;
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(found)
    }

    fn collect(
        &self,
        folder: &str,
        is_wanted: &dyn Fn(&str) -> bool,
        found: &mut Vec<TextFile>,
    ) -> Result<()> {
        for entry in fs::read_dir(self.path(folder))? {
            let entry = entry?;
            let name = entry.file_name();
            let path = format!("{folder}/{}", name.to_string_lossy());
            if entry.file_type()?.is_dir() {
                // What a build wrote, or `npm` brought, is not ours.
                if name != "target" && name != "node_modules" {
                    self.collect(&path, is_wanted, found)?;
                }
            } else if is_wanted(&name.to_string_lossy()) {
                let text = self.read(&path)?;
                found.push(TextFile { path, text });
            }
        }
        Ok(())
    }

    /// Every file below `folder`, whatever is in it, in no order.
    pub(crate) fn all_files(&self, folder: &str) -> Result<Vec<AnyFile>> {
        let mut found = Vec::new();
        let mut waiting = vec![self.path(folder)];
        while let Some(next) = waiting.pop() {
            for entry in fs::read_dir(&next)? {
                let entry = entry?;
                let path = entry.path();
                if entry.file_type()?.is_dir() {
                    waiting.push(path);
                    continue;
                }
                let name = path.strip_prefix(self.path(folder))?.to_string_lossy();
                found.push(AnyFile {
                    name: name.replace('\\', "/"),
                    bytes: fs::read(&path)?,
                });
            }
        }
        Ok(found)
    }

    /// The path of an absolute path from the repository root, with `/` on every system.
    pub(crate) fn relative(&self, absolute: &str) -> Result<String> {
        let inside = Path::new(absolute).strip_prefix(&self.root)?;
        Ok(inside.to_string_lossy().replace('\\', "/"))
    }

    /// All Rust source files that the file checks look at.
    pub(crate) fn rust_files(&self) -> Result<Vec<TextFile>> {
        let mut found = Vec::new();
        for folder in RUST_FOLDERS {
            found.extend(self.files(folder, "rs")?);
        }
        Ok(found)
    }
}

/// Whether the folders in a folder count as well.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Depth {
    /// Only the files directly in it.
    One,
    /// Everything below it.
    All,
}

/// The texts of the files in a folder anywhere whose names are wanted, sorted by path.
pub(crate) fn texts_in(
    folder: &Path,
    depth: Depth,
    is_wanted: &dyn Fn(&str) -> bool,
) -> Result<Vec<String>> {
    let mut paths = Vec::new();
    let mut waiting = vec![folder.to_owned()];
    while let Some(next) = waiting.pop() {
        for entry in fs::read_dir(next)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() && depth == Depth::All {
                waiting.push(entry.path());
            } else if kind.is_file() && is_wanted(&entry.file_name().to_string_lossy()) {
                paths.push(entry.path());
            }
        }
    }
    paths.sort();
    paths.iter().map(|path| text(path)).collect()
}

/// The text of a file at any path.
pub(crate) fn text(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()).into())
}

/// Writes a file at any path, making its folder first.
pub(crate) fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(())
}

/// An empty folder for a test, inside the build folder of the compiler.
#[cfg(test)]
pub(crate) fn temporary_folder(repository: &Repository, name: &str) -> Result<PathBuf> {
    let folder = repository.path("compiler/target/tmp").join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    }
    fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    Ok(folder)
}

/// A file below a folder, with its path relative to that folder.
#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FileBytes {
    /// The path, with `/` on every system.
    pub(crate) path: String,
    /// The content.
    pub(crate) bytes: Vec<u8>,
}

/// All files below `folder` as relative paths and bytes, sorted by path.
#[cfg(test)]
pub(crate) fn files_below(folder: &Path) -> Result<Vec<FileBytes>> {
    let mut found = Vec::new();
    if folder.is_dir() {
        collect_files(folder, "", &mut found)?;
    }
    found.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(found)
}

#[cfg(test)]
fn collect_files(folder: &Path, prefix: &str, found: &mut Vec<FileBytes>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let relative = if prefix.is_empty() {
            name.to_string_lossy().into_owned()
        } else {
            format!("{prefix}/{}", name.to_string_lossy())
        };
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect_files(&path, &relative, found)?;
        } else {
            let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
            found.push(FileBytes {
                path: relative,
                bytes,
            });
        }
    }
    Ok(())
}

/// Whether `xtask codegen` wrote this file.
pub(crate) fn is_generated(path: &str) -> bool {
    path.ends_with("/generated.rs")
}
