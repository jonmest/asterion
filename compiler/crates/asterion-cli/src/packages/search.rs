//! Finds the packages of a program on the disk (PKG-01).

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use asterion_compile::{Dependency, Layer, Used};

use crate::disk;
use crate::packages::git::{self, GitError};
use crate::packages::lock::{self, Fetched};
use crate::packages::manifest::{self, Manifest, ManifestError, Source};
use crate::packages::version::Version;
use crate::packages::workspace::{self, WorkspaceError};

/// A package on the disk.
#[derive(Debug)]
pub(crate) struct Found {
    pub(crate) folder: PathBuf,
    pub(crate) name: Option<String>,
    pub(crate) version: Option<Version>,
    pub(crate) dependencies: Vec<Dependency>,
    /// The packages that may contain foreign code (PKG-11).
    pub(crate) trusted: Vec<String>,
    /// The layers of the package (PKG-09).
    pub(crate) layers: Vec<Layer>,
    /// The full path of the folder, without links.
    pub(crate) full: PathBuf,
    /// How the first package that lists it wrote it, if another package could write the same
    /// (PKG-06).
    pub(crate) source: Option<Source>,
}

/// Why the packages of a program cannot be used.
#[derive(Debug)]
pub(crate) enum PackageError {
    Read {
        path: PathBuf,
        error: io::Error,
    },
    Manifest {
        path: PathBuf,
        error: ManifestError,
    },
    /// A dependency cannot be fetched with Git.
    Git {
        from: PathBuf,
        name: String,
        error: GitError,
    },
    /// `asterion.lock` cannot be used.
    Lock(lock::LockError),
    Workspace(WorkspaceError),
    /// A path dependency of a package from Git leaves the fetched commit.
    Outside {
        from: PathBuf,
        name: String,
    },
    /// A path dependency of a package from Git goes through a link.
    Link {
        from: PathBuf,
        name: String,
        link: PathBuf,
    },
    /// A package from Git says no version.
    NoVersion {
        from: PathBuf,
        name: String,
    },
    /// The folder of a dependency is not a package.
    NoPackage {
        /// The `asterion.toml` that names the dependency.
        from: PathBuf,
        name: String,
        folder: PathBuf,
    },
    /// The package of a dependency has another name than the dependency.
    WrongName {
        from: PathBuf,
        name: String,
        found: String,
    },
    TwoWithOneName {
        name: String,
        first: PathBuf,
        second: PathBuf,
    },
    /// Packages that depend on each other. The first name is also the last one.
    Circle(Vec<String>),
}

impl Display for PackageError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Manifest { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Git { from, name, error } => write!(
                f,
                "{}: the dependency `{name}` cannot be fetched: {error}",
                from.display()
            ),
            Self::Lock(error) => write!(f, "{error}"),
            Self::Workspace(error) => write!(f, "{error}"),
            Self::Outside { from, name } => write!(
                f,
                "{}: the dependency `{name}` of a package from Git has to stay inside its commit",
                from.display()
            ),
            Self::Link { from, name, link } => write!(
                f,
                "{}: the dependency `{name}` of a package from Git goes through a link: {}",
                from.display(),
                link.display()
            ),
            Self::NoVersion { from, name } => write!(
                f,
                "{}: the dependency `{name}` comes from Git, so its `asterion.toml` needs a \
                 `version`, such as `version = \"0.1.0\"`",
                from.display()
            ),
            Self::NoPackage { from, name, folder } => write!(
                f,
                "{}: the dependency `{name}` is not a package: there is no `{}` in {}",
                from.display(),
                manifest::FILE,
                folder.display()
            ),
            Self::WrongName { from, name, found } => write!(
                f,
                "{}: the dependency `{name}` is the package `{found}`. A dependency has the name \
                 of its package",
                from.display()
            ),
            Self::TwoWithOneName {
                name,
                first,
                second,
            } => write!(
                f,
                "two packages are called `{name}`: {} and {}",
                first.display(),
                second.display()
            ),
            Self::Circle(names) => match names.as_slice() {
                [only, _] => write!(f, "the package `{only}` depends on itself"),
                _ => write!(
                    f,
                    "these packages depend on each other: {}",
                    names.join(" -> ")
                ),
            },
        }
    }
}

/// The package at `path` and all packages that it needs. The first one is the package at `path`.
/// A single file, or a folder without `asterion.toml`, is a package without a name and without
/// dependencies.
pub(crate) fn find(path: &Path) -> Result<Packages, PackageError> {
    let lock = workspace::lock_folder(path).map_err(PackageError::Workspace)?;
    let mut search = Search {
        lock_folder: lock.clone(),
        ..Search::default()
    };
    let folder = disk::full_path(path).map_err(|error| PackageError::Read {
        path: path.to_owned(),
        error,
    })?;
    search.load(path, &folder, None)?;
    Ok(Packages {
        found: search.packages,
        fetched: search.fetched,
        lock,
    })
}

/// The package from Git at `shown`, which is inside `checkout`, and all packages that it needs.
/// `lock` is the folder with the `asterion.lock` of the program that uses it. Its
/// `[dev_dependencies]` are not read (PKG-18).
pub(crate) fn find_fetched(
    shown: &Path,
    checkout: &Path,
    lock: &Path,
) -> Result<Packages, PackageError> {
    let mut search = Search {
        lock_folder: lock.to_owned(),
        ..Search::default()
    };
    let folder = disk::full_path(shown).map_err(|error| PackageError::Read {
        path: shown.to_owned(),
        error,
    })?;
    search.load(shown, &folder, Some(checkout))?;
    Ok(Packages {
        found: search.packages,
        fetched: search.fetched,
        lock: lock.to_owned(),
    })
}

/// The packages of a program.
#[derive(Debug)]
pub(crate) struct Packages {
    /// All of them. The first one is the program itself.
    pub(crate) found: Vec<Found>,
    /// Those that come from Git.
    pub(crate) fetched: Vec<Fetched>,
    /// The folder with the `asterion.lock` of the program: its workspace, or itself (PKG-04).
    pub(crate) lock: PathBuf,
}

#[derive(Default)]
struct Search {
    packages: Vec<Found>,
    /// The place of each package in `packages`, by its full path. A package that is reached by two
    /// paths is one package.
    known: BTreeMap<PathBuf, usize>,
    /// The packages whose dependencies are being read right now.
    way: Vec<usize>,
    fetched: Vec<Fetched>,
    /// The folder of the program, next to its `asterion.lock`.
    lock_folder: PathBuf,
}

impl Search {
    /// Adds the package in `folder` and what it needs. `shown` is the path that messages show, and
    /// `folder` is the same without links. `fetched_from` is its commit if it came from Git.
    /// Returns its place in `packages`.
    fn load(
        &mut self,
        shown: &Path,
        folder: &Path,
        fetched_from: Option<&Path>,
    ) -> Result<usize, PackageError> {
        if let Some(index) = self.known.get(folder).copied() {
            return match self.way.iter().position(|other| *other == index) {
                Some(start) => Err(self.circle(start)),
                None => Ok(index),
            };
        }
        let file = shown.join(manifest::FILE);
        let manifest = read(&file)?;
        let name = manifest.as_ref().map(|manifest| manifest.name.clone());
        let trusted = manifest.as_ref().map(|manifest| manifest.trusted.clone());
        let layers = manifest.as_ref().map(|manifest| manifest.layers.clone());
        let version = manifest
            .as_ref()
            .and_then(|manifest| manifest.version.clone());
        self.check_name(name.as_deref(), shown)?;
        let index = self.packages.len();
        self.known.insert(folder.to_owned(), index);
        self.packages.push(Found {
            folder: shown.to_owned(),
            name,
            version,
            dependencies: Vec::new(),
            trusted: trusted.unwrap_or_default(),
            layers: layers.unwrap_or_default(),
            full: folder.to_owned(),
            source: None,
        });
        self.way.push(index);
        let mut dependencies = Vec::new();
        let (always, for_tests) = manifest.map_or_else(Default::default, |manifest| {
            (manifest.dependencies, manifest.dev_dependencies)
        });
        // Only the tests of the program itself run, so only its dependencies for tests are
        // needed (PKG-18). A package from Git is never the program.
        let for_tests = if index == 0 && fetched_from.is_none() {
            for_tests
        } else {
            Vec::new()
        };
        let always = always.into_iter().map(|wanted| (wanted, Used::Everywhere));
        let for_tests = for_tests.into_iter().map(|wanted| (wanted, Used::InTests));
        let all: Vec<_> = always.chain(for_tests).collect();
        for (wanted, used) in all {
            let package = self.dependency(&file, shown, &wanted, fetched_from)?;
            dependencies.push(Dependency {
                name: wanted.name,
                package,
                used,
            });
        }
        self.way.pop();
        if let Some(package) = self.packages.get_mut(index) {
            package.dependencies = dependencies;
        }
        Ok(index)
    }

    /// Adds the package that the file `from` in the folder `around` names as a dependency.
    /// `fetched_from` is the commit that `around` came from, if it came from Git.
    fn dependency(
        &mut self,
        from: &Path,
        around: &Path,
        wanted: &manifest::Dependency,
        fetched_from: Option<&Path>,
    ) -> Result<usize, PackageError> {
        let mut fetched = None;
        let shown = match &wanted.source {
            Source::Path(path) => match fetched_from {
                Some(checkout) => inside_checkout(checkout, around, path)
                    .map_err(|problem| path_problem(from, &wanted.name, problem))?,
                None => around.join(path),
            },
            Source::Git(commit) => {
                let checkout = git::checkout(commit).map_err(|error| PackageError::Git {
                    from: from.to_owned(),
                    name: wanted.name.clone(),
                    error,
                })?;
                let locked = lock::entries(&self.lock_folder).map_err(PackageError::Lock)?;
                lock::check_checkout(&self.lock_folder, &locked, commit, &checkout)
                    .map_err(PackageError::Lock)?;
                let folder = git_folder(from, &wanted.name, &checkout, commit)?;
                fetched = Some((commit, checkout));
                folder
            }
        };
        let missing = || PackageError::NoPackage {
            from: from.to_owned(),
            name: wanted.name.clone(),
            folder: shown.clone(),
        };
        let folder = disk::full_path(&shown).map_err(|_| missing())?;
        let origin = match &fetched {
            Some((_, checkout)) => Some(checkout.as_path()),
            None => fetched_from,
        };
        let index = self.load(&shown, &folder, origin)?;
        // A path inside a commit means nothing to a package outside of it.
        if fetched.is_some() || fetched_from.is_none() {
            self.remember_source(index, &wanted.source);
        }
        let package = self.packages.get(index);
        if let Some((commit, checkout)) = fetched {
            // Without a version, nobody could see what a later commit promises (PKG-17).
            let version = package.and_then(|package| package.version.clone());
            let version = version.ok_or_else(|| PackageError::NoVersion {
                from: from.to_owned(),
                name: wanted.name.clone(),
            })?;
            self.fetched.push(Fetched {
                name: wanted.name.clone(),
                commit: commit.clone(),
                checkout,
                folder: shown.clone(),
                version,
            });
        }
        let found = package.and_then(|package| package.name.clone());
        match found {
            Some(found) if found == wanted.name => Ok(index),
            Some(found) => Err(PackageError::WrongName {
                from: from.to_owned(),
                name: wanted.name.clone(),
                found,
            }),
            None => Err(missing()),
        }
    }

    /// Remembers how the first package that lists the package at `index` wrote it (PKG-06).
    fn remember_source(&mut self, index: usize, source: &Source) {
        let package = self.packages.get_mut(index);
        if let Some(package) = package.filter(|package| package.source.is_none()) {
            package.source = Some(source.clone());
        }
    }

    /// Two different packages with the same name cannot be in one program.
    fn check_name(&self, name: Option<&str>, folder: &Path) -> Result<(), PackageError> {
        let mut others = self.packages.iter();
        let same = others.find(|other| name.is_some() && other.name.as_deref() == name);
        match (same, name) {
            (Some(first), Some(name)) => Err(PackageError::TwoWithOneName {
                name: name.to_owned(),
                first: first.folder.clone(),
                second: folder.to_owned(),
            }),
            (Some(_) | None, _) => Ok(()),
        }
    }

    /// The packages on the way from the one at `start`, which is reached again.
    fn circle(&self, start: usize) -> PackageError {
        let way = self.way.iter().skip(start);
        let names = way.chain(self.way.get(start));
        let name = |index: &usize| {
            let package = self.packages.get(*index);
            package.and_then(|package| package.name.clone())
        };
        PackageError::Circle(names.filter_map(name).collect())
    }
}

/// Why a path dependency of a package from Git cannot be used.
enum PathProblem {
    /// The path leaves the fetched commit.
    Leaves,
    /// A part of the path is a link.
    Link(PathBuf),
    /// The path cannot be read.
    Disk { path: PathBuf, error: io::Error },
}

/// The path of a dependency inside `checkout`, if it stays inside and goes through no link.
/// `around` is the folder of the package that declares it, inside `checkout`.
fn inside_checkout(checkout: &Path, around: &Path, path: &str) -> Result<PathBuf, PathProblem> {
    let relative = around
        .strip_prefix(checkout)
        .map_err(|_| PathProblem::Leaves)?;
    let parts = relative.components().chain(Path::new(path).components());
    let mut current = PathBuf::new();
    for part in parts {
        match part {
            Component::CurDir => {}
            Component::Normal(name) => {
                current.push(name);
                let full = checkout.join(&current);
                let is_link = disk::is_link(&full).map_err(|error| PathProblem::Disk {
                    path: full.clone(),
                    error,
                })?;
                if is_link {
                    return Err(PathProblem::Link(full));
                }
            }
            Component::ParentDir => {
                if !current.pop() {
                    return Err(PathProblem::Leaves);
                }
            }
            Component::RootDir | Component::Prefix(_) => return Err(PathProblem::Leaves),
        }
    }
    Ok(checkout.join(current))
}

/// The folder of a package from Git in `commit`, inside `checkout`. A `path` has to stay inside
/// the checkout and go through no link.
pub(crate) fn git_folder(
    from: &Path,
    name: &str,
    checkout: &Path,
    commit: &manifest::Commit,
) -> Result<PathBuf, PackageError> {
    let Some(path) = commit.folder.as_deref() else {
        return Ok(checkout.to_owned());
    };
    inside_checkout(checkout, checkout, path).map_err(|problem| path_problem(from, name, problem))
}

/// The package error for a path dependency of a package from Git that cannot be used.
fn path_problem(from: &Path, name: &str, problem: PathProblem) -> PackageError {
    match problem {
        PathProblem::Leaves => PackageError::Outside {
            from: from.to_owned(),
            name: name.to_owned(),
        },
        PathProblem::Link(link) => PackageError::Link {
            from: from.to_owned(),
            name: name.to_owned(),
            link,
        },
        PathProblem::Disk { path, error } => PackageError::Read { path, error },
    }
}

/// Reads an `asterion.toml`. `None` if there is none.
fn read(file: &Path) -> Result<Option<Manifest>, PackageError> {
    let failed = |error| PackageError::Read {
        path: file.to_owned(),
        error,
    };
    let bytes = match disk::read(file) {
        Ok(bytes) => bytes,
        // A single file is a package too, and has no folder for the file.
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(error) => return Err(failed(error)),
    };
    let text = String::from_utf8(bytes)
        .map_err(|error| failed(io::Error::new(ErrorKind::InvalidData, error)))?;
    let manifest = manifest::parse(&text).map_err(|error| PackageError::Manifest {
        path: file.to_owned(),
        error,
    })?;
    Ok(Some(manifest))
}
