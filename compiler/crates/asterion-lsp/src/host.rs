//! What the server gets from the program that starts it: the files on the disk. The server reads
//! no file itself (STD-12).

use std::path::{Path, PathBuf};

use asterion_compile::{Package, PackedError, Source};

/// Reads the packages of a program from the disk.
pub trait Host {
    /// The packages of the program that the file at `path` belongs to, with its test files: its
    /// own package first, and then those that it needs (PKG-01). A file of the standard library
    /// gives the modules that are in its folder, with their whole paths, such as `std/core/list`. The
    /// paths of the sources are written as [`Host::real_path`] writes them.
    ///
    /// # Errors
    /// If the packages cannot be found or read, with the message that `asterion build` would show.
    fn packages(&mut self, path: &Path) -> Result<Loaded, Unreadable>;

    /// The path without links and without `.` and `..`, or the path itself if there is no such
    /// file.
    fn real_path(&mut self, path: &Path) -> PathBuf;

    /// The folder with the sources of the standard library that this program brings, each written
    /// where [`library_file`] says, so that the editor can show them. `None` if there is none.
    fn library_folder(&mut self) -> Option<PathBuf>;

    /// Whether a file belongs to a package that came from a Git repository (PKG-13).
    fn is_git_file(&self, _path: &Path) -> bool {
        false
    }

    /// The content of a file that `std/system/embed` puts into a program (PRG-54): `path` from the folder of
    /// the modules of the package that `source` is a file of. Its text is left out.
    ///
    /// # Errors
    /// If the file cannot be read.
    fn packed(&self, _source: &Source, _path: &str) -> Result<Vec<u8>, PackedError> {
        Err(PackedError::NoFiles)
    }

    /// Whether the editor has sent something that was not read yet, or does so in this moment. The
    /// server then puts off what nobody waits for.
    fn has_input(&mut self) -> bool {
        false
    }

    /// The same for a longer moment, before the server does what can take a second. Somebody who
    /// types would wait for it.
    fn is_busy(&mut self) -> bool {
        self.has_input()
    }

    /// A file in each package of the same workspace that may use the package of `path`.
    fn workspace_files(&mut self, _path: &Path) -> Vec<PathBuf> {
        Vec::new()
    }
}

/// Where the source of a module of the standard library, such as `std/core/list` or `prelude`, is in
/// the folder of [`Host::library_folder`]: `list.ast` and `prelude.ast`, as in `stdlib/src`, and
/// `yaml/lib.ast` for a folder.
#[must_use]
pub fn library_file(folder: &Path, module: &str) -> PathBuf {
    let path = asterion_compile::library_path(module);
    folder.join(path.strip_prefix("std/").unwrap_or(&path))
}

/// What the files that were read are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Role {
    /// A program, with the packages that it needs.
    #[default]
    Program,
    /// The standard library, as somebody changes it. Its modules are the only package.
    Library,
    /// A copy of the standard library that is only there to be read. Its problems are not shown.
    LibraryCopy,
}

/// The packages of a program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loaded {
    /// The folder of the package that the file belongs to, or the file itself if it belongs to no
    /// package. For the standard library, the folder with its prelude. Files with the same folder
    /// are analyzed together.
    pub root: PathBuf,
    /// The packages, that of the file first.
    pub packages: Vec<Package>,
    /// What they are.
    pub role: Role,
}

/// Why the packages of a file cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
    /// The packages or their files are wrong, as the message says.
    Packages(String),
}
