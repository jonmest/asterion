//! What the language server reads from the disk: the packages of a file that is open in the
//! editor, found as the other commands find them (PKG-24).

use std::io;
use std::path::{Path, PathBuf};

use asterion_compile::Package;
use asterion_lsp::{Host, Loaded, Unreadable};

use crate::disk;
use crate::packages::manifest;
use crate::packages::offers;
use crate::packages::search;
use crate::packages::version::Version;
use crate::packages::workspace;
use crate::program::{self, Files};

/// The disk, as the language server sees it.
pub(crate) struct Disk;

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

    fn real_path(&mut self, path: &Path) -> PathBuf {
        disk::full_path(path).unwrap_or_else(|_| path.to_owned())
    }
}

/// The folder of the package of a file: the nearest folder above it with an `asterion.toml`. A
/// file outside of any package is a program of its own, as for `asterion run` (PKG-01).
fn package_of(path: &Path) -> Result<PathBuf, Unreadable> {
    let path = disk::full_path(path).unwrap_or_else(|_| path.to_owned());
    let has_manifest = |folder: &&Path| disk::is_file(&folder.join(manifest::FILE));
    let Some(folder) = path.ancestors().skip(1).find(has_manifest) else {
        return Ok(path);
    };
    match workspace::at(folder) {
        Ok(None) => Ok(folder.to_owned()),
        Ok(Some(_)) => Err(Unreadable::Packages(format!(
            "{}: this file belongs to no package of the workspace in {}",
            path.display(),
            folder.display()
        ))),
        Err(error) => Err(Unreadable::Packages(error.to_string())),
    }
}

/// The packages of the program at `root` with the test files of its own package (MOD-03), as
/// `asterion test` reads them. `asterion.lock` is neither read nor written: the editor only shows
/// the code. `None` if they cannot be read, which is then written to `err`.
fn read(root: &Path, err: &mut Vec<u8>) -> io::Result<Option<Vec<Package>>> {
    let found = match search::find(root) {
        Ok(packages) => packages.found,
        Err(error) => {
            err.extend(error.to_string().into_bytes());
            return Ok(None);
        }
    };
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
            offers,
            sources,
        });
    }
    Ok(Some(packages))
}
