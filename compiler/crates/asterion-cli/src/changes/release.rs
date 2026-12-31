//! `asterion publish`: makes the Git tag of a new version of a package, after it was tested and
//! compared with the versions before it (PKG-25).

use std::fmt::{self, Display, Formatter};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_compile::Change;

use crate::changes::publish::{self, State};
use crate::packages::git::{self, GitError, Own, Release};
use crate::packages::lock::{self, LockError, Mode};
use crate::packages::manifest::{self, Commit};
use crate::packages::search::{self, PackageError};
use crate::packages::version::{Numbers, Version};
use crate::packages::workspace;
use crate::program::Session;
use crate::run::Replace;
use crate::test::Chosen;
use crate::{test, text};

/// Why a version is not published.
#[derive(Debug)]
enum ReleaseError {
    Packages(PackageError),
    Lock(LockError),
    Git(GitError),
    /// The folder has no `asterion.toml`.
    NoPackage(PathBuf),
    /// The package has no version.
    NoVersion(PathBuf),
    /// The repository has no commit.
    NoCommit(String),
    /// Files that are not in the last commit, as Git lists them.
    Uncommitted(String),
    /// A commit was made while the package was tested.
    Moved,
    /// The package or an earlier version of it has errors, which were shown.
    Broken(Version),
    /// The code uses `echo` or `todo`: where it does (PRG-77).
    Unfinished(String),
    /// The version is lower than the changes need, or exists already.
    TooLow {
        version: Version,
        /// The nearest earlier version.
        before: Version,
        least: Numbers,
    },
    /// A later version that is compatible does not have everything that this one has.
    NotKept {
        version: Version,
        later: Version,
    },
}

impl Display for ReleaseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Packages(error) => write!(f, "{error}"),
            Self::Lock(error) => write!(f, "{error}"),
            Self::Git(error) => write!(f, "{error}"),
            Self::NoPackage(path) => {
                write!(
                    f,
                    "{}: there is no `{}` here",
                    path.display(),
                    manifest::FILE
                )
            }
            Self::NoVersion(path) => write!(
                f,
                "{}: a package needs a `version` to be published, such as `version = \"0.1.0\"`",
                path.join(manifest::FILE).display()
            ),
            Self::NoCommit(repository) => write!(
                f,
                "the Git repository {repository} has no commit yet, so there is nothing to publish"
            ),
            Self::Uncommitted(files) => write!(
                f,
                "these files are not in the last commit, which is what others would get:\n{files}\n\
                 Commit them, or list them in `.gitignore`"
            ),
            Self::Moved => write!(
                f,
                "a commit was made while the package was tested: run the command again"
            ),
            Self::Broken(version) => write!(
                f,
                "the earlier version {version} has errors, so it cannot be compared with this one"
            ),
            Self::Unfinished(places) => write!(f, "{places}"),
            Self::TooLow {
                version,
                before,
                least,
            } if version == before => write!(
                f,
                "the version {version} is published already: the smallest version that these \
                 changes allow is {least}"
            ),
            Self::TooLow {
                version,
                before,
                least,
            } => write!(
                f,
                "the version {version} is too low for these changes after {before}: the smallest \
                 one that they allow is {least}"
            ),
            Self::NotKept { version, later } => write!(
                f,
                "the version {later} exists already, and code that works with {version} would \
                 stop working with it: publish these changes in a version after {later}"
            ),
        }
    }
}

/// A version of a package that is going to be published.
struct Planned {
    own: Own,
    name: String,
    version: Version,
    /// The commit that gets the Git tag.
    commit: String,
    /// The folder with the `asterion.lock` of the package.
    lock: PathBuf,
}

/// What `asterion publish` does after a package passed all checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Goal {
    /// It makes the Git tag.
    Tag,
    /// It only says so.
    Check,
}

/// Compares and tests the package at `path`, and makes the Git tag of its version if that is the
/// goal. Nothing is sent anywhere.
pub(crate) fn run(
    path: &Path,
    goal: Goal,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let planned = match compared(path, out, err)? {
        Ok(planned) => planned,
        Err(error) => return failed(&error, err),
    };
    // The tests print their results themselves.
    out.flush()?;
    let code = test::run(path, &Session::new(), Chosen::all(Replace::No), err)?;
    let code = code.unwrap_or(ExitCode::SUCCESS);
    if code != ExitCode::SUCCESS {
        writeln!(err, "a test failed, so nothing was published")?;
        return Ok(code);
    }
    let Planned { own, version, .. } = &planned;
    let tag = git::tag_name(own.folder.as_deref(), &version.to_string());
    // The tests can add packages to `asterion.lock`, and they can take a while.
    if let Err(error) = still_committed(&planned) {
        return failed(&error, err);
    }
    if goal == Goal::Check {
        writeln!(out, "`asterion publish` would make the Git tag `{tag}`")?;
        return Ok(ExitCode::SUCCESS);
    }
    let message = format!("{} {version}", planned.name);
    let remote = own
        .make_tag(&tag, &planned.commit, &message)
        .and_then(|()| own.remote());
    match remote {
        Ok(remote) => {
            // The repository chooses both names, and people copy the command.
            let word = |name: String| text::shell_word(&name);
            // Git would read a name that starts with `-` as an option.
            let remote = remote.filter(|remote| !remote.starts_with('-'));
            let remote = remote.map_or_else(|| "<repository>".to_owned(), word);
            let pushed = text::shell_word(&tag);
            writeln!(
                out,
                "made the Git tag `{tag}`. Others get it after `git push {remote} {pushed}`"
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Err(error) => failed(&ReleaseError::Git(error), err),
    }
}

fn failed(error: &ReleaseError, err: &mut impl Write) -> io::Result<ExitCode> {
    writeln!(err, "{error}")?;
    Ok(ExitCode::FAILURE)
}

/// The version that the package at `path` can publish, after comparing it with the others.
fn compared(
    path: &Path,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<Result<Planned, ReleaseError>> {
    let planned = match planned(path) {
        Ok(planned) => planned,
        Err(error) => return Ok(Err(error)),
    };
    let tags = match git::tags(&planned.own.url()) {
        Ok(tags) => tags,
        Err(error) => return Ok(Err(ReleaseError::Git(error))),
    };
    let releases = git::releases(&tags, planned.own.folder.as_deref());
    let outcome = compare(&planned, &releases, out, err)?;
    Ok(outcome.map(|()| planned))
}

/// Reads what is going to be published. An error if the files are not those of the last commit.
fn planned(path: &Path) -> Result<Planned, ReleaseError> {
    let manifest = search::manifest(path).map_err(ReleaseError::Packages)?;
    let manifest = manifest.ok_or_else(|| ReleaseError::NoPackage(path.to_owned()))?;
    let version = manifest.version;
    let version = version.ok_or_else(|| ReleaseError::NoVersion(path.to_owned()))?;
    let own = Own::around(path).map_err(ReleaseError::Git)?;
    let commit = own.last_commit();
    let commit = commit.map_err(|_| ReleaseError::NoCommit(own.url()))?;
    let lock = workspace::lock_folder(path)
        .map_err(|error| ReleaseError::Packages(PackageError::Workspace(error)))?;
    let planned = Planned {
        own,
        name: manifest.name,
        version,
        commit,
        lock,
    };
    still_committed(&planned)?;
    Ok(planned)
}

/// An error if the files are not those of the commit that gets the Git tag.
fn still_committed(planned: &Planned) -> Result<(), ReleaseError> {
    let files = planned.own.uncommitted().map_err(ReleaseError::Git)?;
    if !files.is_empty() {
        return Err(ReleaseError::Uncommitted(files));
    }
    let commit = planned.own.last_commit().map_err(ReleaseError::Git)?;
    if commit != planned.commit {
        return Err(ReleaseError::Moved);
    }
    Ok(())
}

/// Compares the planned version with the nearest finished one before it, and with the nearest one
/// after it, as far as they are compatible. `releases` are in the order of their versions.
fn compare(
    planned: &Planned,
    releases: &[Release],
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<Result<(), ReleaseError>> {
    let Planned { name, version, .. } = planned;
    // The commit is fetched as others will fetch it. So a file that is not in it, or a dependency
    // outside of the repository, is found before anyone else finds it.
    let now = match state(planned, version, &planned.commit, err)? {
        Ok(now) => now,
        Err(error) => return Ok(Err(error)),
    };
    if let Some(unfinished) = now.unfinished {
        return Ok(Err(ReleaseError::Unfinished(unfinished)));
    }
    // A version with a tag counts as its numbers (PKG-14).
    let is_related = |other: &&Release| {
        other.version.is_finished() && other.version.is_compatible(&version.finished())
    };
    let mut related = releases.iter().filter(is_related);
    let is_published = releases.iter().any(|other| other.version == *version);
    match related.clone().rfind(|other| other.version <= *version) {
        Some(before) => {
            let changes = match changes(planned, &now, before, err)? {
                Ok(changes) => changes,
                Err(error) => return Ok(Err(error)),
            };
            publish::describe(&changes, out)?;
            let least = before
                .version
                .next_after(asterion_compile::number(&changes));
            if is_published || !version.at_least(least) {
                let least = smallest(planned, &now, releases, least, err)?;
                return Ok(least.and_then(|least| Err(too_low(version, &before.version, least))));
            }
            let before = &before.version;
            writeln!(
                out,
                "the version {version} is right for these changes after {before}"
            )?;
        }
        None if is_published => {
            return Ok(Err(too_low(version, version, version.numbers())));
        }
        None => writeln!(
            out,
            "`{name}` {version} is not compared, because no earlier version has to be compatible \
             with it"
        )?,
    }
    match related.find(|other| version.is_finished() && other.version > *version) {
        Some(later) => kept(planned, &now, later, out, err),
        None => Ok(Ok(())),
    }
}

fn too_low(version: &Version, before: &Version, least: Numbers) -> ReleaseError {
    ReleaseError::TooLow {
        version: version.clone(),
        before: before.clone(),
        least,
    }
}

/// The smallest version that is allowed, from `least` on. A version that exists already cannot be
/// used again, and then the changes since that one count.
fn smallest(
    planned: &Planned,
    now: &State,
    releases: &[Release],
    mut least: Numbers,
    err: &mut impl Write,
) -> io::Result<Result<Numbers, ReleaseError>> {
    let mut finished = releases.iter().filter(|other| other.version.is_finished());
    // Each step looks at higher versions only.
    while let Some(taken) = finished.find(|other| other.version.numbers() == least) {
        let changes = match changes(planned, now, taken, err)? {
            Ok(changes) => changes,
            Err(error) => return Ok(Err(error)),
        };
        least = taken.version.next_after(asterion_compile::number(&changes));
    }
    Ok(Ok(least))
}

/// Compares the planned version with a later one that exists already, because code that uses the
/// planned one can move there.
fn kept(
    planned: &Planned,
    now: &State,
    later: &Release,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<Result<(), ReleaseError>> {
    let then = match state(planned, &later.version, &later.tag.commit, err)? {
        Ok(then) => then,
        Err(error) => return Ok(Err(error)),
    };
    let changes = publish::compare(&then, now).changes;
    let least = planned
        .version
        .next_after(asterion_compile::number(&changes));
    if later.version.at_least(least) {
        return Ok(Ok(()));
    }
    writeln!(out, "from {} to {}:", planned.version, later.version)?;
    publish::describe(&changes, out)?;
    Ok(Err(ReleaseError::NotKept {
        version: planned.version.clone(),
        later: later.version.clone(),
    }))
}

/// What changed between an earlier version and the planned one.
fn changes(
    planned: &Planned,
    now: &State,
    before: &Release,
    err: &mut impl Write,
) -> io::Result<Result<Vec<Change>, ReleaseError>> {
    let before = state(planned, &before.version, &before.tag.commit, err)?;
    Ok(before.map(|before| publish::compare(now, &before).changes))
}

/// The state of the package at a commit of its repository, fetched as a dependency is.
fn state(
    planned: &Planned,
    version: &Version,
    commit: &str,
    err: &mut impl Write,
) -> io::Result<Result<State, ReleaseError>> {
    let Planned {
        own, name, lock, ..
    } = planned;
    let commit = Commit {
        url: own.url(),
        id: commit.to_owned(),
        folder: own.folder.clone(),
    };
    let fetched = || {
        let checkout = git::checkout(&commit).map_err(ReleaseError::Git)?;
        lock::hash_of_folder(&checkout, name, &checkout).map_err(ReleaseError::Lock)?;
        let folder = search::git_folder(&checkout, name, &checkout, &commit);
        Ok((folder.map_err(ReleaseError::Packages)?, checkout))
    };
    let (folder, checkout) = match fetched() {
        Ok(fetched) => fetched,
        Err(error) => return Ok(Err(error)),
    };
    let state = publish::state_fetched(&folder, &checkout, lock, Mode::Leave, err)?;
    Ok(state.ok_or_else(|| ReleaseError::Broken(version.clone())))
}
