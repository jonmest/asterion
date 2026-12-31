//! Which package a command is about: the one around the folder or the file that it is given
//! (PKG-32).

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::fs::DirEntry;
use std::iter;
use std::path::{Component, Path, PathBuf};

use crate::disk;
use crate::packages::manifest::FILE;

/// How many of the packages below a folder a message names.
const SHOWN: usize = 5;

/// What a command is about.
#[derive(Debug)]
pub(crate) struct Place {
    /// The folder of a package or of a workspace. Or a folder or a file that is in none, which is a
    /// program of its own.
    pub(crate) path: PathBuf,
    /// The file that was asked about, if it is one of several of the package.
    pub(crate) file: Option<PathBuf>,
}

impl Place {
    /// What is around `path`, which can be something that is not there.
    pub(crate) fn around(path: &Path) -> Result<Self, OnlyBelow> {
        let alone = || Self {
            path: path.to_owned(),
            file: None,
        };
        if disk::is_file(path) {
            let folder = Some(path).filter(|path| disk::is_source(path));
            let folder = folder.and_then(folder_of_module);
            return Ok(folder.map_or_else(alone, |folder| Self {
                path: folder,
                file: Some(path.to_owned()),
            }));
        }
        if !disk::is_folder(path) {
            return Ok(alone());
        }
        if let Some(path) = folder(path) {
            return Ok(Self { path, file: None });
        }
        let below = packages_below(path);
        if below.is_empty() {
            return Ok(alone());
        }
        Err(OnlyBelow {
            path: path.to_owned(),
            packages: below,
        })
    }

    /// The folder or the file, for a command that starts a program: a file of a package has to be the
    /// one where the package starts (PRG-01).
    pub(crate) fn program(self) -> Result<PathBuf, NotMain> {
        match self.file {
            Some(file) if !is_main(&self.path, &file) => Err(NotMain {
                file,
                package: self.path,
            }),
            Some(_) | None => Ok(self.path),
        }
    }
}

/// The nearest folder with an `asterion.toml`: `path` itself or one above it.
pub(crate) fn folder(path: &Path) -> Option<PathBuf> {
    if has_manifest(path) {
        return Some(path.to_owned());
    }
    above(path).map(|found| found.shown)
}

/// The folder of the package that the command was started in, or the current folder if that is none.
pub(crate) fn here() -> PathBuf {
    let here = Path::new(".");
    folder(here).unwrap_or_else(|| here.to_owned())
}

/// The folder of the package that has the file at `path` as a module, in `src/` or in `tests/`.
fn folder_of_module(path: &Path) -> Option<PathBuf> {
    let found = above(path)?;
    let is_module = found.inside.starts_with("src") || found.inside.starts_with("tests");
    is_module.then_some(found.shown)
}

/// A folder with an `asterion.toml` above a path.
struct Above {
    /// How messages name the folder: as it was written if that is enough, for short paths.
    shown: PathBuf,
    /// The path from that folder.
    inside: PathBuf,
}

/// The nearest folder above `path` with an `asterion.toml`.
fn above(path: &Path) -> Option<Above> {
    // The parent of what ends in `..`, as text, is another folder than the one above it.
    let written = iter::successors(Some(path), |path| path.file_name().and(path.parent()));
    let written = written.skip(1).find(|above| has_manifest(above));
    if let Some(folder) = written {
        let is_here = folder.as_os_str().is_empty();
        return Some(Above {
            shown: if is_here { Path::new(".") } else { folder }.to_owned(),
            inside: path.strip_prefix(folder).ok()?.to_owned(),
        });
    }
    let full = disk::full_path(path).ok()?;
    let folder = full.ancestors().skip(1).find(|above| has_manifest(above))?;
    Some(Above {
        shown: from_here(folder).unwrap_or_else(|| folder.to_owned()),
        inside: full.strip_prefix(folder).ok()?.to_owned(),
    })
}

/// The path of `folder`, which is without links, if it is above the current one: `..` or `../..`.
fn from_here(folder: &Path) -> Option<PathBuf> {
    let here = disk::current_folder().and_then(|here| disk::full_path(&here));
    let depth = here.ok()?.strip_prefix(folder).ok()?.components().count();
    (depth > 0).then(|| iter::repeat_n(Component::ParentDir, depth).collect())
}

fn has_manifest(folder: &Path) -> bool {
    disk::is_file(&folder.join(FILE))
}

/// Whether `file` is where the package in `folder` starts.
fn is_main(folder: &Path, file: &Path) -> bool {
    let main = disk::full_path(&folder.join("src/main.ast")).ok();
    main.is_some() && main == disk::full_path(file).ok()
}

/// The packages in the folders below `folder`, in a fixed order, and one more than a message names
/// at most. What is inside of a package is a part of it.
fn packages_below(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        if found.len() > SHOWN {
            break;
        }
        if has_manifest(&next) {
            found.push(next.strip_prefix(".").unwrap_or(&next).to_owned());
            continue;
        }
        // The last one is looked at first.
        folders.extend(folders_in(&next).into_iter().rev());
    }
    found
}

/// The folders directly in `folder`, in a fixed order, without hidden ones and links. None if it
/// cannot be read.
fn folders_in(folder: &Path) -> Vec<PathBuf> {
    let entries = disk::entries(folder).unwrap_or_default();
    let folders = entries.iter().filter(|entry| {
        let is_hidden = entry.file_name().as_encoded_bytes().starts_with(b".");
        !is_hidden && entry.file_type().is_ok_and(|kind| kind.is_dir())
    });
    let mut found: Vec<_> = folders.map(DirEntry::path).collect();
    found.sort();
    found
}

/// A folder that is in no package, but has some below it.
#[derive(Debug)]
pub(crate) struct OnlyBelow {
    path: PathBuf,
    packages: Vec<PathBuf>,
}

impl Display for OnlyBelow {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.path == Path::new(".") {
            f.write_str("this folder")?;
        } else {
            write!(f, "{}", self.path.display())?;
        }
        f.write_str(" is not a package and not inside of one, but it contains the packages ")?;
        for (index, package) in self.packages.iter().take(SHOWN).enumerate() {
            let before = if index == 0 { "" } else { ", " };
            // With the `/`, it is a folder for each command. For `asterion update`, a name without one
            // is that of a package (PKG-15).
            write!(f, "{before}`{}/`", package.display())?;
        }
        if self.packages.len() > SHOWN {
            f.write_str(", and more")?;
        }
        f.write_str(": write the folder of one of them, or list them in a workspace (PKG-04)")
    }
}

impl Error for OnlyBelow {}

/// A file of a package that is not the one where it starts.
#[derive(Debug)]
pub(crate) struct NotMain {
    file: PathBuf,
    package: PathBuf,
}

impl Display for NotMain {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is only a module of the package in {}: write the folder instead, because a program \
             starts in `src/main.ast`",
            self.file.display(),
            self.package.display()
        )
    }
}

impl Error for NotMain {}
