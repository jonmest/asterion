//! Finds the packages of a program on the disk (PKG-01).

use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use asterion_compile::{Dependency, Layer, Used};

use crate::disk;
use crate::packages::git;
use crate::packages::lock::{self, Fetched};
use crate::packages::manifest::{self, Commit, Manifest, Source};
use crate::packages::search::choices::{Asker, Choices, Keep};
use crate::packages::search::problem::{self, PackageError};
use crate::packages::search::targets::{self, Targets};
use crate::packages::version::{Requirement, Version};
use crate::packages::workspace;

/// A package on the disk.
#[derive(Debug)]
pub(crate) struct Found {
    pub(crate) folder: PathBuf,
    pub(crate) name: Option<String>,
    pub(crate) version: Option<Version>,
    /// The versions of `asterion` that it is for (PKG-33).
    pub(crate) asterion: Option<Requirement>,
    pub(crate) dependencies: Vec<Dependency>,
    /// The system effects that each of its dependencies may use, by its name (PKG-11).
    pub(crate) allowed: BTreeMap<String, Vec<String>>,
    /// The layers of the package (PKG-09).
    pub(crate) layers: Vec<Layer>,
    /// What the package is compiled for (PKG-03).
    pub(crate) targets: Targets,
    /// The full path of the folder, without links.
    pub(crate) full: PathBuf,
    /// How the first package that lists it wrote it, if another package could write the same
    /// (PKG-06).
    pub(crate) source: Option<Source>,
    /// Whether it is in a commit that came from Git, so that nobody here can change it.
    pub(crate) is_fetched: bool,
}

/// The package at `path` and all packages that it needs. The first one is the package at `path`.
/// A single file, or a folder without `asterion.toml`, is a package without a name and without
/// dependencies.
pub(crate) fn find(path: &Path) -> Result<Packages, PackageError> {
    find_with(path, Keep::Always)
}

/// The same, with another meaning of the versions in `asterion.lock`.
pub(crate) fn find_with(path: &Path, keep: Keep) -> Result<Packages, PackageError> {
    let lock = workspace::lock_folder(path).map_err(PackageError::Workspace)?;
    let entries = lock::entries(&lock).map_err(PackageError::Lock)?;
    Choices::new(entries, keep).settle(|choices| one(path, &lock, choices))
}

/// The packages of several programs that share the `asterion.lock` in `lock`, with one version of
/// each package.
pub(crate) fn all(
    paths: &[PathBuf],
    lock: &Path,
    choices: &mut Choices,
) -> Result<Vec<Packages>, PackageError> {
    choices.settle(|choices| paths.iter().map(|path| one(path, lock, choices)).collect())
}

/// The packages of the program at `path`.
fn one(path: &Path, lock: &Path, choices: &mut Choices) -> Result<Packages, PackageError> {
    let folder = disk::full_path(path).map_err(|error| PackageError::Read {
        path: path.to_owned(),
        error,
    })?;
    let mut search = Search::new(lock, choices);
    search.load(path, &folder, None)?;
    Ok(search.packages())
}

/// The package from Git at `shown`, which is inside `checkout`, and all packages that it needs.
/// `lock` is the folder with the `asterion.lock` of the program that uses it. Its
/// `[dev_dependencies]` are not read (PKG-18).
pub(crate) fn find_fetched(
    shown: &Path,
    checkout: &Path,
    lock: &Path,
) -> Result<Packages, PackageError> {
    let folder = disk::full_path(shown).map_err(|error| PackageError::Read {
        path: shown.to_owned(),
        error,
    })?;
    let entries = lock::entries(lock).map_err(PackageError::Lock)?;
    // The package can be older or newer than what the file was written for.
    Choices::new(entries, Keep::WhereItFits).settle(|choices| {
        let mut search = Search::new(lock, choices);
        search.load(shown, &folder, Some(checkout))?;
        Ok(search.packages())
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

struct Search<'choices> {
    packages: Vec<Found>,
    /// The place of each package in `packages`, by its full path. A package that is reached by two
    /// paths is one package.
    known: BTreeMap<PathBuf, usize>,
    /// The packages whose dependencies are being read right now.
    way: Vec<usize>,
    fetched: Vec<Fetched>,
    /// The folder with the `asterion.lock` of the program.
    lock_folder: PathBuf,
    /// The versions of the packages that are asked for by version.
    choices: &'choices mut Choices,
}

/// Where a dependency is.
struct Origin {
    /// The path of its folder that messages show.
    shown: PathBuf,
    /// Set if the dependency itself names a repository.
    fetched: Option<FromGit>,
}

/// A commit that was fetched for a dependency.
struct FromGit {
    commit: Commit,
    checkout: PathBuf,
    /// The Git tag, if the commit was chosen by version.
    tag: Option<String>,
}

impl<'choices> Search<'choices> {
    fn new(lock: &Path, choices: &'choices mut Choices) -> Self {
        Self {
            packages: Vec::new(),
            known: BTreeMap::new(),
            way: Vec::new(),
            fetched: Vec::new(),
            lock_folder: lock.to_owned(),
            choices,
        }
    }

    /// What was found.
    fn packages(self) -> Packages {
        Packages {
            found: self.packages,
            fetched: self.fetched,
            lock: self.lock_folder,
        }
    }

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
        let allowed = manifest.as_ref().map(Manifest::allowed);
        let layers = manifest.as_ref().map(|manifest| manifest.layers.clone());
        let version = manifest
            .as_ref()
            .and_then(|manifest| manifest.version.clone());
        let asterion = manifest
            .as_ref()
            .and_then(|manifest| manifest.asterion.clone());
        self.check_name(name.as_deref(), shown)?;
        let index = self.packages.len();
        self.known.insert(folder.to_owned(), index);
        self.packages.push(Found {
            folder: shown.to_owned(),
            name,
            version,
            asterion,
            dependencies: Vec::new(),
            allowed: allowed.unwrap_or_default(),
            layers: layers.unwrap_or_default(),
            targets: targets::of(manifest.as_ref(), shown),
            full: folder.to_owned(),
            source: None,
            is_fetched: fetched_from.is_some(),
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
        let Origin { shown, fetched } = self.origin(from, around, wanted, fetched_from)?;
        let missing = || problem::no_package(from, &wanted.name, &shown);
        let folder = disk::full_path(&shown).map_err(|_| missing())?;
        let origin = match &fetched {
            Some(fetched) => Some(fetched.checkout.as_path()),
            None => fetched_from,
        };
        let index = self.load(&shown, &folder, origin)?;
        // A path inside a commit means nothing to a package outside of it.
        if fetched.is_some() || fetched_from.is_none() {
            self.remember_source(index, &wanted.source);
        }
        let package = self.packages.get(index);
        if let Some(fetched) = fetched {
            // Without a version, nobody could see what a later commit promises (PKG-17).
            let version = package.and_then(|package| package.version.clone());
            let version = version.ok_or_else(|| PackageError::NoVersion {
                from: from.to_owned(),
                name: wanted.name.clone(),
            })?;
            self.fetched
                .push(checked(&wanted.name, shown.clone(), fetched, version)?);
        }
        let found = package.and_then(|package| package.name.clone());
        match found {
            Some(found) if found == wanted.name => Ok(index),
            Some(found) => Err(problem::wrong_name(from, &wanted.name, &found)),
            None => Err(missing()),
        }
    }

    /// Where a dependency is, after fetching it if it comes from Git. The parameters are those of
    /// `dependency`.
    fn origin(
        &mut self,
        from: &Path,
        around: &Path,
        wanted: &manifest::Dependency,
        fetched_from: Option<&Path>,
    ) -> Result<Origin, PackageError> {
        let name = &wanted.name;
        let last = self.way.last().and_then(|index| self.packages.get(*index));
        let folder = last.map_or_else(|| around.to_owned(), |package| package.full.clone());
        let asker = Asker {
            way: self.names(&self.way).join(" -> "),
            is_program: self.way.len() < 2,
            folder: &folder,
            file: from,
        };
        let (commit, tag) = match &wanted.source {
            Source::Path(path) => {
                let shown = match fetched_from {
                    Some(checkout) => inside_checkout(checkout, around, path)
                        .map_err(|problem| path_problem(from, name, problem))?,
                    None => around.join(path),
                };
                let fetched = None;
                return Ok(Origin { shown, fetched });
            }
            Source::Git(commit) => {
                self.choices.pin(&asker, name, commit)?;
                (commit.clone(), None)
            }
            Source::Version(versioned) => {
                let (commit, tag) = self.choices.choose(&asker, name, versioned)?;
                (commit, Some(tag))
            }
        };
        let checkout = match git::checkout(&commit) {
            Ok(checkout) => checkout,
            Err(error) => {
                let moved = tag.and_then(|_| self.choices.why_missing(&asker, name, &commit.url));
                return Err(moved.unwrap_or_else(|| PackageError::Git {
                    from: from.to_owned(),
                    name: name.clone(),
                    error,
                }));
            }
        };
        lock::check_checkout(&self.lock_folder, self.choices.locked(), &commit, &checkout)
            .map_err(PackageError::Lock)?;
        Ok(Origin {
            shown: git_folder(from, name, &checkout, &commit)?,
            fetched: Some(FromGit {
                commit,
                checkout,
                tag,
            }),
        })
    }

    /// The names of the packages at these places.
    fn names(&self, places: &[usize]) -> Vec<String> {
        let packages = places.iter().filter_map(|index| self.packages.get(*index));
        packages
            .filter_map(|package| package.name.clone())
            .collect()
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
        let way: Vec<_> = way.chain(self.way.get(start)).copied().collect();
        PackageError::Circle(self.names(&way))
    }
}

/// A fetched package in the folder `shown`. If it was chosen by version, its `asterion.toml` has
/// to say the version that its Git tag says (PKG-13).
fn checked(
    name: &str,
    shown: PathBuf,
    from: FromGit,
    version: Version,
) -> Result<Fetched, PackageError> {
    let FromGit {
        commit,
        checkout,
        tag,
    } = from;
    let right = git::tag_name(commit.folder.as_deref(), &version.to_string());
    match tag {
        Some(tag) if tag != right => Err(PackageError::WrongTag {
            name: name.to_owned(),
            tag,
            version,
        }),
        tag => Ok(Fetched {
            name: name.to_owned(),
            commit,
            tag,
            checkout,
            folder: shown,
            version,
        }),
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
    commit: &Commit,
) -> Result<PathBuf, PackageError> {
    let Some(path) = commit.folder.as_deref() else {
        return Ok(checkout.to_owned());
    };
    inside_checkout(checkout, checkout, path).map_err(|problem| path_problem(from, name, problem))
}

/// What the `asterion.toml` of the package in `folder` says. `None` if there is none.
pub(crate) fn manifest(folder: &Path) -> Result<Option<Manifest>, PackageError> {
    read(&folder.join(manifest::FILE))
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
    let manifest = manifest::parse(&text);
    let manifest =
        manifest.map_err(|error| PackageError::Mistake(error.mistake().shown(file, &text)));
    manifest.map(Some)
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
