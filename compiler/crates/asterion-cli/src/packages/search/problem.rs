//! Why the packages of a program cannot be used.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::path::{Path, PathBuf};

use asterion_spec::SpecRule;

use crate::packages::git::GitError;
use crate::packages::lock;
use crate::packages::manifest::{self, At, ManifestError, Mistake};
use crate::packages::search::find::Found;
use crate::packages::version::{self, Requirement, Version};
use crate::packages::workspace::WorkspaceError;

/// Why the packages of a program cannot be used.
#[derive(Debug)]
pub(crate) enum PackageError {
    Read {
        path: PathBuf,
        error: io::Error,
    },
    /// The message about a mistake in an `asterion.toml`.
    Mistake(String),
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
    /// Packages ask for versions of one package that no single version is enough for (PKG-07).
    Disagree(Vec<Asked>),
    /// `asterion.lock` has another version of a package than the one that is asked for.
    Stale(Box<Stale>),
    /// No version of a package is chosen yet, where none may be chosen.
    NotChosen {
        from: PathBuf,
        name: String,
    },
    /// The Git tags of a repository cannot be read.
    Tags {
        from: PathBuf,
        name: String,
        error: GitError,
    },
    /// No Git tag of the repository names a version that is asked for.
    NoRelease(Box<NoRelease>),
    /// The package at a Git tag has another version than the Git tag says.
    WrongTag {
        name: String,
        tag: String,
        version: Version,
    },
    /// The Git tag of a version points to another commit than `asterion.lock` says.
    TagMoved(Box<TagMoved>),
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
            Self::Mistake(message) => write!(f, "{message}"),
            Self::Git { from, name, error } => write!(
                f,
                "{}: the dependency `{name}` cannot be fetched: {error}",
                from.display()
            ),
            Self::Lock(error) => write!(f, "{error}"),
            Self::Workspace(error) => write!(f, "{error}"),
            Self::Outside { from, name } => write!(
                f,
                "{}: the `path` of the dependency `{name}` points outside of the Git repository of \
                 this package",
                from.display()
            ),
            Self::Link { from, name, link } => write!(
                f,
                "{}: the `path` of the dependency `{name}` contains a link, which is not allowed \
                 in a package from Git: {}",
                from.display(),
                link.display()
            ),
            Self::NoVersion { from, name } => no_version(f, from, name),
            Self::Disagree(asked) => disagree(f, asked),
            Self::Stale(stale) => write!(f, "{stale}"),
            Self::NotChosen { from, name } => not_chosen(f, from, name),
            Self::Tags { from, name, error } => write!(
                f,
                "{}: the versions of the dependency `{name}` cannot be read: {error}",
                from.display()
            ),
            Self::NoRelease(missing) => write!(f, "{missing}"),
            Self::WrongTag { name, tag, version } => wrong_tag(f, name, tag, version),
            Self::TagMoved(moved) => write!(f, "{moved}"),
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
            Self::Circle(names) => circle(f, names),
        }
    }
}

/// The error about the folder of a dependency, which is no package.
pub(super) fn no_package(from: &Path, name: &str, folder: &Path) -> PackageError {
    let (file, folder) = (manifest::FILE, folder.display());
    let problem = format!("is not a package: there is no `{file}` in {folder}");
    of_dependency(from, name, &problem)
}

/// The error about a dependency whose package is called `found`.
pub(super) fn wrong_name(from: &Path, name: &str, found: &str) -> PackageError {
    let problem = format!("is called `{found}` in its own `asterion.toml`: write that name");
    of_dependency(from, name, &problem)
}

/// The error about the dependency `name` in the file `from`.
fn of_dependency(from: &Path, name: &str, problem: &str) -> PackageError {
    let mistake = Mistake {
        rule: SpecRule::PKG_01,
        at: At::Dependency(name.to_owned()),
        message: format!("the dependency `{name}` {problem}"),
        notes: Vec::new(),
    };
    PackageError::Mistake(mistake.in_file(from))
}

/// The error about the first package that is for other versions of `asterion` than this one (PKG-33).
pub(crate) fn other_asterion(found: &[Found]) -> Option<PackageError> {
    let mut others = found.iter().filter_map(|package| {
        let asterion = package.asterion.clone();
        let other = asterion.filter(|asterion| !version::is_this(asterion))?;
        let file = package.folder.join(manifest::FILE);
        let mistake = ManifestError::OtherCompiler(other).mistake();
        Some(PackageError::Mistake(mistake.in_file(&file)))
    });
    others.next()
}

/// A package from Git whose `asterion.toml` has no version.
fn no_version(f: &mut Formatter<'_>, from: &Path, name: &str) -> fmt::Result {
    write!(
        f,
        "{}: the dependency `{name}` is from Git, so its `asterion.toml` needs a `version`, such \
         as `version = \"0.1.0\"`",
        from.display()
    )
}

/// A package whose version still has to be chosen.
fn not_chosen(f: &mut Formatter<'_>, from: &Path, name: &str) -> fmt::Result {
    write!(
        f,
        "{}: `{}` has no version of `{name}` yet: run `asterion test` or `asterion build`, which \
         chooses one",
        from.display(),
        lock::FILE
    )
}

/// A Git tag that says another version than the package at its commit.
fn wrong_tag(f: &mut Formatter<'_>, name: &str, tag: &str, version: &Version) -> fmt::Result {
    write!(
        f,
        "the Git tag `{tag}` of `{name}` is on a commit whose `{}` says the version {version}: \
         ask its author for a correct release, or use another version",
        manifest::FILE
    )
}

/// Packages that depend on each other.
fn circle(f: &mut Formatter<'_>, names: &[String]) -> fmt::Result {
    match names {
        [only, _] => write!(f, "the package `{only}` depends on itself"),
        _ => write!(
            f,
            "these packages depend on each other: {}",
            names.join(" -> ")
        ),
    }
}

/// What one package asks for of another one (PKG-07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asked {
    /// The way from the program to the package that asks, such as `shop -> invoices`.
    pub(crate) by: String,
    /// Whether the program itself asks, and not one of its dependencies.
    pub(crate) is_direct: bool,
    pub(crate) name: String,
    /// The address of the repository.
    pub(crate) url: String,
    pub(crate) what: What,
}

/// A part of what a repository has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum What {
    /// One of these versions.
    Version(Requirement),
    /// The commit with this ID.
    Commit(String),
}

/// Shows which packages ask for what, and the way to each.
fn disagree(f: &mut Formatter<'_>, asked: &[Asked]) -> fmt::Result {
    let Some(first) = asked.first() else {
        return Ok(());
    };
    write!(
        f,
        "a program can have only one version of `{}`, and these packages need different ones:",
        first.name
    )?;
    let is_one_repository = asked.iter().all(|other| other.url == first.url);
    for Asked { by, url, what, .. } in asked {
        match what {
            What::Version(version) => write!(f, "\n  {by} needs {version}")?,
            What::Commit(id) => write!(f, "\n  {by} needs the commit {id}")?,
        }
        if !is_one_repository {
            write!(f, " from {url}")?;
        }
    }
    Ok(())
}

/// A version in `asterion.lock` that is not one of those that a package asks for.
#[derive(Debug)]
pub(crate) struct Stale {
    pub(crate) from: PathBuf,
    pub(crate) name: String,
    pub(crate) asked: Requirement,
    /// The version in the file. `None` if the file has a commit that no version chose, or one of
    /// another repository.
    pub(crate) locked: Option<String>,
}

impl Display for Stale {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            from,
            name,
            asked,
            locked,
        } = self;
        let from = from.display();
        write!(
            f,
            "{from}: this file asks for the version {asked} of `{name}`, but `{}` has ",
            lock::FILE
        )?;
        match locked {
            Some(version) => write!(f, "{version}")?,
            None => write!(f, "a commit of it without a version")?,
        }
        write!(f, ". Run `asterion update {name}` to choose again")
    }
}

/// A version that no Git tag of the repository names.
#[derive(Debug)]
pub(crate) struct NoRelease {
    pub(crate) from: PathBuf,
    pub(crate) name: String,
    pub(crate) asked: Requirement,
    /// The Git tag of the highest version.
    pub(crate) newest: Option<String>,
}

impl Display for NoRelease {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            from,
            name,
            asked,
            newest,
        } = self;
        let from = from.display();
        write!(f, "{from}: there is no version of `{name}` for {asked}: ")?;
        match newest {
            Some(tag) => write!(f, "the newest Git tag of a version is `{tag}`"),
            None => write!(
                f,
                "the repository has no Git tag for a version, such as `v1.4.0`"
            ),
        }
    }
}

/// A Git tag that was moved to another commit after its version was chosen.
#[derive(Debug)]
pub(crate) struct TagMoved {
    pub(crate) name: String,
    pub(crate) tag: String,
    /// The commit in `asterion.lock`.
    pub(crate) locked: String,
    /// The commit that the Git tag points to now.
    pub(crate) now: String,
}

impl Display for TagMoved {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            name,
            tag,
            locked,
            now,
        } = self;
        write!(
            f,
            "the Git tag `{tag}` of `{name}` was moved: it was at the commit {locked}, and is at \
             {now} now. A version never changes, so ask the author of `{name}` why. To use the \
             new commit anyway, run `asterion update --accept {name}`"
        )
    }
}
