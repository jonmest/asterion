//! What the language server reads from the disk: the packages of a file that is open in the
//! editor, found as the other commands find them (PKG-24).

use std::io;
use std::path::{Path, PathBuf};

use asterion_compile::{Package, PackedError, Source};
use asterion_lsp::{Host, Loaded, Unreadable};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use sha2::{Digest, Sha256};

use crate::build::packed;
use crate::disk;
use crate::packages::lock;
use crate::packages::manifest;
use crate::packages::offers;
use crate::packages::search::{self, Keep, nearest};
use crate::packages::version::Version;
use crate::packages::workspace;
use crate::program::{self, Files};

/// The disk, as the language server sees it.
pub(crate) struct Disk;

/// How many characters of the hash of the standard library are in the name of its folder.
const HASH_LENGTH: usize = 12;

/// How long the server waits for a question about a change before it analyzes the change. Nobody
/// notices that errors come this much later.
const A_MOMENT: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 5_000_000,
};

impl Host for Disk {
    fn packages(&mut self, path: &Path) -> Result<Loaded, Unreadable> {
        let root = package_of(path)?;
        let mut messages = Vec::new();
        let read = read(&root, &mut messages);
        let failed = || {
            let messages = String::from_utf8_lossy(&messages);
            Unreadable::Packages(messages.trim_end().to_owned())
        };
        match read {
            Ok(Some(mut packages)) => {
                let sources = packages.iter_mut().flat_map(|package| &mut package.sources);
                for source in sources {
                    source.path = self
                        .real_path(Path::new(&source.path))
                        .to_string_lossy()
                        .into_owned();
                }
                Ok(Loaded { root, packages })
            }
            Ok(None) => Err(failed()),
            Err(error) => Err(Unreadable::Packages(format!("{}: {error}", root.display()))),
        }
    }

    fn packed(&self, source: &Source, path: &str) -> Result<Vec<u8>, PackedError> {
        packed::read(&packed::folder_of(source), path)
    }

    fn real_path(&mut self, path: &Path) -> PathBuf {
        disk::full_path(path).unwrap_or_else(|_| path.to_owned())
    }

    fn is_git_file(&self, path: &Path) -> bool {
        let full = disk::full_path(path).unwrap_or_else(|_| path.to_owned());
        disk::cache().is_some_and(|cache| full.starts_with(cache.join("git")))
    }

    fn has_input(&mut self) -> bool {
        let input = io::stdin();
        let mut heard = [PollFd::new(&input, PollFlags::IN)];
        poll(&mut heard, Some(&A_MOMENT)).is_ok_and(|heard| heard > 0)
    }

    fn workspace_files(&mut self, path: &Path) -> Vec<PathBuf> {
        let Ok(root) = package_of(path) else {
            return Vec::new();
        };
        let root = disk::full_path(&root).unwrap_or(root);
        let Ok(members) = workspace::sharing(&root) else {
            return Vec::new();
        };
        let files = members
            .into_iter()
            .filter(|member| disk::full_path(member).map_or(true, |full| full != root));
        files.map(|member| member.join(manifest::FILE)).collect()
    }

    /// `<cache>/<version>/stdlib`, such as `~/.cache/asterion/0.1.0-3fa2c91b07de/stdlib`. The
    /// version is that of the program and the start of a hash of all modules of the library, so
    /// that a program with other sources writes them into another folder. A file that is missing
    /// or differs is written again.
    fn library_folder(&mut self) -> Option<PathBuf> {
        let folder = disk::cache()?.join(library_version()).join("stdlib");
        for (module, text) in asterion_compile::library() {
            let path = asterion_lsp::library_file(&folder, module);
            if disk::read(&path).ok().as_deref() != Some(text.as_bytes()) {
                disk::write_read_only(&path, text.as_bytes()).ok()?;
            }
        }
        Some(folder)
    }
}

/// The name of the folder of the standard library of this program.
fn library_version() -> String {
    let mut hash = Sha256::new();
    for (module, text) in asterion_compile::library() {
        hash.update(module.as_bytes());
        hash.update([0]);
        hash.update(text.as_bytes());
        hash.update([0]);
    }
    let hex = lock::hex(&hash.finalize());
    let short = hex.get(..HASH_LENGTH).unwrap_or(&hex);
    format!("{}-{short}", env!("CARGO_PKG_VERSION"))
}

/// The folder of the package of a file: the nearest folder above it with an `asterion.toml`. A
/// file outside of any package is a program of its own, as for `asterion run` (PKG-01).
fn package_of(path: &Path) -> Result<PathBuf, Unreadable> {
    let path = disk::full_path(path).unwrap_or_else(|_| path.to_owned());
    let Some(folder) = path.parent().and_then(nearest::folder) else {
        return Ok(path);
    };
    match workspace::at(&folder) {
        Ok(None) => Ok(folder),
        Ok(Some(_)) => Err(Unreadable::Packages(format!(
            "{}: this file belongs to no package of the workspace in {}",
            path.display(),
            folder.display()
        ))),
        Err(error) => Err(Unreadable::Packages(error.to_string())),
    }
}

/// The packages of the program at `root` with the test files of its own package (MOD-03), as
/// `asterion test` reads them. `asterion.lock` says which versions are used, and is not written: the
/// editor only shows the code. `None` if they cannot be read, which is then written to `err`.
fn read(root: &Path, err: &mut Vec<u8>) -> io::Result<Option<Vec<Package>>> {
    let found = match search::find_with(root, Keep::Only) {
        Ok(packages) => packages.found,
        Err(error) => {
            err.extend(error.to_string().into_bytes());
            return Ok(None);
        }
    };
    if let Some(problem) = search::other_asterion(&found) {
        err.extend(problem.to_string().into_bytes());
        return Ok(None);
    }
    let mut packages = Vec::new();
    for (offers, package) in offers::all(&found).into_iter().zip(found) {
        let files = if packages.is_empty() {
            Files::WithTests
        } else {
            Files::Program
        };
        let Some(sources) = program::sources(&package.folder, files, err)? else {
            return Ok(None);
        };
        packages.push(Package {
            name: package.name,
            line: package.version.as_ref().map(Version::line),
            dependencies: package.dependencies,
            layers: package.layers,
            targets: package.targets.package,
            offers,
            sources,
            excerpts: Vec::new(),
        });
    }
    Ok(Some(packages))
}
