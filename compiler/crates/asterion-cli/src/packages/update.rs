//! `asterion update`, which moves the packages from Git to the commits that the `asterion.toml`
//! files name, after it compared what they promise (PKG-17).

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::slice;

use crate::changes::publish::{self, Comparison, TooLow};
use crate::packages::lock::{self, Entry, Fetched, Mode};
use crate::packages::manifest::Commit;
use crate::packages::search::PackageError;
use crate::packages::workspace::{self, WorkspaceError};
use crate::packages::{git, manifest, search};

/// Writes the `asterion.lock` of the program at `path` anew. A package that moves to another
/// commit is compared with what it was. If it changed more than its version says, nothing is
/// written, unless its name is in `accepted`.
pub(crate) fn run(
    path: &Path,
    accepted: &[String],
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Scope { lock, fetched } = match scope(path) {
        Ok(scope) => scope,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let locked = match lock::entries(&lock) {
        Ok(locked) => locked,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let mut seen = BTreeSet::new();
    let mut refused = Vec::new();
    for package in &fetched {
        let is_moved =
            |entry: &&Entry| entry.name == package.name && entry.commit != package.commit;
        let Some(before) = locked.iter().find(is_moved) else {
            continue;
        };
        if !seen.insert(&package.name) {
            continue;
        }
        let Some(Moved {
            comparison,
            too_low,
        }) = moved(&lock, package, before, err)?
        else {
            return Ok(ExitCode::FAILURE);
        };
        let earlier = before.version.as_deref().unwrap_or("an unknown version");
        writeln!(out, "{}: {earlier} -> {}", package.name, package.version)?;
        comparison.list(out)?;
        if let Some(too_low) = too_low.filter(|_| !accepted.contains(&package.name)) {
            refused.push((&package.name, too_low));
        }
    }
    for (name, too_low) in &refused {
        refuse(name, too_low, err)?;
    }
    if !refused.is_empty() {
        return Ok(ExitCode::FAILURE);
    }
    if let Err(error) = lock::check(&lock, &fetched, Mode::Renew) {
        writeln!(err, "{error}")?;
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

/// What an update is about.
struct Scope {
    /// The folder with `asterion.lock`.
    lock: PathBuf,
    /// The packages from Git of every program that uses this file.
    fetched: Vec<Fetched>,
}

/// The problem of a workspace whose packages need two commits of one package, if the program at
/// `path` is in such a workspace.
pub(crate) fn two_commits(path: &Path) -> Option<PackageError> {
    // A package on its own has nothing to disagree with.
    if workspace::sharing(path).is_ok_and(|programs| programs.len() < 2) {
        return None;
    }
    let problem = scope(path).err()?;
    let is_this = matches!(
        problem,
        PackageError::Workspace(WorkspaceError::TwoCommits { .. })
    );
    is_this.then_some(problem)
}

/// How two commits that differ are written. The same commit can be named with another address
/// or folder, and then those are shown too.
fn written_apart(one: &Commit, other: &Commit) -> [String; 2] {
    let is_same_id = one.id == other.id;
    [one, other].map(|commit| {
        let folder = commit.folder.as_deref().unwrap_or(".");
        if is_same_id {
            format!("{} of {}, folder `{folder}`", commit.id, commit.url)
        } else {
            commit.id.clone()
        }
    })
}

/// Finds the packages from Git of the program at `path`. In a workspace, those of all its
/// packages are found, because they share one `asterion.lock` and one commit of each (PKG-04).
fn scope(path: &Path) -> Result<Scope, PackageError> {
    let lock = workspace::lock_folder(path).map_err(PackageError::Workspace)?;
    let programs = workspace::sharing(path).map_err(PackageError::Workspace)?;
    let mut fetched: Vec<Fetched> = Vec::new();
    for program in programs {
        for package in search::find(&program)?.fetched {
            let other = fetched.iter().find(|other| other.name == package.name);
            if let Some(other) = other.filter(|other| other.commit != package.commit) {
                return Err(PackageError::Workspace(WorkspaceError::TwoCommits {
                    path: lock.join(manifest::FILE),
                    name: package.name,
                    commits: written_apart(&other.commit, &package.commit),
                }));
            }
            fetched.push(package);
        }
    }
    Ok(Scope { lock, fetched })
}

/// Tells the user that a package changed more than its two versions say.
fn refuse(name: &str, too_low: &TooLow, err: &mut impl Write) -> io::Result<()> {
    let TooLow { before, now, least } = too_low;
    let problem = match now.cmp(before) {
        Ordering::Less => format!(
            "`{name}` moves back from {before} to {now}, and the changes on the way can break \
             your code"
        ),
        Ordering::Equal => format!(
            "`{name}` changed, but its version is still {now}: with these changes it has to be \
             {}",
            before.needs_after(*least)
        ),
        Ordering::Greater => format!(
            "`{name}` changed more than its version says: with these changes, {now} after \
             {before} has to be {}",
            before.needs_after(*least)
        ),
    };
    writeln!(
        err,
        "{problem}. Nothing was updated. If your code works with the changes, run `asterion \
         update --accept {name}`"
    )
}

/// What a move of a package to another commit changes.
struct Moved {
    comparison: Comparison,
    /// Set if the versions of the two commits do not fit the changes.
    too_low: Option<TooLow>,
}

/// Compares a package with what it was at the commit that `asterion.lock` names. `None` if that
/// cannot be done, which is then reported.
fn moved(
    program: &Path,
    package: &Fetched,
    before: &Entry,
    err: &mut impl Write,
) -> io::Result<Option<Moved>> {
    let checkout = match git::checkout(&before.commit) {
        Ok(checkout) => checkout,
        Err(error) => {
            let name = &package.name;
            writeln!(
                err,
                "the earlier commit of `{name}` cannot be fetched: {error}"
            )?;
            return Ok(None);
        }
    };
    // The copy of the earlier commit can have changed since it was fetched (PKG-08).
    let entries = slice::from_ref(before);
    if let Err(problem) = lock::check_checkout(program, entries, &before.commit, &checkout) {
        writeln!(err, "{problem}")?;
        return Ok(None);
    }
    let earlier = match search::git_folder(program, &package.name, &checkout, &before.commit) {
        Ok(earlier) => earlier,
        Err(problem) => {
            writeln!(err, "{problem}")?;
            return Ok(None);
        }
    };
    let now = publish::state_fetched(
        &package.folder,
        &package.checkout,
        program,
        Mode::Leave,
        err,
    )?;
    let before = publish::state_fetched(&earlier, &checkout, program, Mode::Leave, err)?;
    let (Some(now), Some(before)) = (now, before) else {
        return Ok(None);
    };
    let too_low = match publish::too_low(&now, &before) {
        Ok(too_low) => too_low,
        Err(publish::CompareError::NoVersion) => {
            let problem = PackageError::NoVersion {
                from: program.join(manifest::FILE),
                name: package.name.clone(),
            };
            writeln!(err, "{problem}")?;
            return Ok(None);
        }
    };
    Ok(Some(Moved {
        comparison: publish::compare(&now, &before),
        too_low,
    }))
}
