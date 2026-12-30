//! Runs `asterion update`.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::slice;

use crate::changes::publish::{self, Comparison, TooLow};
use crate::disk;
use crate::packages::lock::{self, Entry, Fetched, Mode};
use crate::packages::manifest::Commit;
use crate::packages::search::{Choices, Keep, Newer, PackageError, Raised};
use crate::packages::update::allowed::{self, Updated};
use crate::packages::update::arguments::{Named, Wanted};
use crate::packages::update::manifests::{self, Edit};
use crate::packages::workspace::{self, WorkspaceError};
use crate::packages::{git, manifest, search};
use crate::program::Session;

/// Writes the `asterion.lock` of the program anew. A package that moves to another commit is
/// compared with what it was. If it changed more than its version says, nothing is written, unless
/// it is one of those that may.
pub(crate) fn run(
    wanted: &Wanted,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Update {
        scope,
        locked,
        manifests,
        choices,
    } = match plan(wanted) {
        Ok(update) => update,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let Some(moves) = compare(wanted, &scope, &locked, out, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Scope {
        lock,
        fetched,
        programs,
    } = scope;
    let library = &Session::at(&wanted.folder);
    if moves == Moves::Some && !allowed::are_enough(programs, &manifests, library, err)? {
        writeln!(
            err,
            "nothing was updated. If this is right, change `{}` as it says, and run `asterion update` \
             again",
            manifest::FILE
        )?;
        return Ok(ExitCode::FAILURE);
    }
    if let Err(error) = lock::check(&lock, &fetched, Mode::Renew) {
        writeln!(err, "{error}")?;
        return Ok(ExitCode::FAILURE);
    }
    manifests::write(&manifests)?;
    let newer = choices.newer();
    if newer.is_empty() && fetched.iter().all(|package| is_locked(package, &locked)) {
        writeln!(out, "{}", nothing_moves(wanted, &fetched))?;
    }
    mention(&newer, out)?;
    Ok(ExitCode::SUCCESS)
}

/// Whether an update gives a package another commit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Moves {
    None,
    Some,
}

/// Lists what changes in each package that moves. `None` if one of them changed more than its version
/// says and may not, or cannot be compared, which is then said.
fn compare(
    wanted: &Wanted,
    scope: &Scope,
    locked: &[Entry],
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<Option<Moves>> {
    let mut seen = BTreeSet::new();
    let mut refused = Vec::new();
    for package in &scope.fetched {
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
        }) = moved(&scope.lock, package, before, err)?
        else {
            return Ok(None);
        };
        let earlier = before.version.as_deref().unwrap_or("an unknown version");
        writeln!(out, "{}: {earlier} -> {}", package.name, package.version)?;
        comparison.list(out)?;
        if let Some(too_low) = too_low.filter(|_| !wanted.accepted.contains(&package.name)) {
            refused.push((&package.name, too_low));
        }
    }
    for (name, too_low) in &refused {
        refuse(name, too_low, err)?;
    }
    if !refused.is_empty() {
        return Ok(None);
    }
    Ok(Some(if seen.is_empty() {
        Moves::None
    } else {
        Moves::Some
    }))
}

/// Why no package has another commit after an update.
fn nothing_moves(wanted: &Wanted, fetched: &[Fetched]) -> String {
    if fetched.is_empty() {
        return "there are no packages from Git here, so nothing can be updated".to_owned();
    }
    let names = wanted.names.iter();
    let names: Vec<_> = names.map(|named| format!(" of `{}`", named.name)).collect();
    format!(
        "nothing newer{} fits what `{}` asks for",
        names.join(" or"),
        manifest::FILE
    )
}

/// Whether `asterion.lock` had this commit of the package already.
fn is_locked(package: &Fetched, locked: &[Entry]) -> bool {
    let mut locked = locked.iter();
    locked.any(|entry| entry.name == package.name && entry.commit == package.commit)
}

/// Says which packages have a newer version that an update does not choose by itself.
fn mention(newer: &[Newer], out: &mut impl Write) -> io::Result<()> {
    for Newer {
        name,
        chosen,
        newest,
    } in newer
    {
        let next = newest.shortest();
        writeln!(
            out,
            "{name}: {newest} is newer than {chosen}, and not compatible with it: `asterion \
             update {name}@{next}` moves to it"
        )?;
    }
    Ok(())
}

/// What an update will do.
struct Update {
    scope: Scope,
    /// What `asterion.lock` says before it.
    locked: Vec<Entry>,
    /// The `asterion.toml` files, with the versions that they will ask for.
    manifests: Vec<Edit>,
    choices: Choices,
}

/// Why `asterion update` has nothing that it could do.
#[derive(Debug)]
enum UpdateError {
    Packages(PackageError),
    Manifest(io::Error),
    /// A package that no package from Git is called like.
    Unknown(String),
    /// A package in `name@2` that the program does not ask for by version itself.
    NotAsked(String),
}

impl Display for UpdateError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Packages(error) => write!(f, "{error}"),
            Self::Manifest(error) => write!(f, "{}: {error}", manifest::FILE),
            Self::Unknown(name) => write!(
                f,
                "the program has no package `{name}` from Git. A folder is written with `/`, such \
                 as `./{name}`"
            ),
            Self::NotAsked(name) => write!(
                f,
                "no `{}` here asks for a version of `{name}`, so there is none to change: only \
                 the packages that need `{name}` can move to another one",
                manifest::FILE
            ),
        }
    }
}

/// Chooses the versions for an update. Nothing is written.
fn plan(wanted: &Wanted) -> Result<Update, UpdateError> {
    let path = &wanted.folder;
    let workspace = |error| UpdateError::Packages(PackageError::Workspace(error));
    let lock = workspace::lock_folder(path).map_err(workspace)?;
    let programs = workspace::sharing(path).map_err(workspace)?;
    let locked = lock::entries(&lock);
    let locked = locked.map_err(|error| UpdateError::Packages(PackageError::Lock(error)))?;
    let mut manifests = manifests::read(&programs).map_err(UpdateError::Manifest)?;
    let full = programs.iter().map(|program| disk::full_path(program));
    let full: Vec<_> = full
        .collect::<Result<_, _>>()
        .map_err(UpdateError::Manifest)?;
    let mut raised = Vec::new();
    for Named { name, version } in &wanted.names {
        let Some(version) = version else { continue };
        if !manifests::raise(&mut manifests, name, version) {
            return Err(UpdateError::NotAsked(name.clone()));
        }
        raised.push(Raised {
            name: name.clone(),
            version: version.clone(),
            programs: full.clone(),
        });
    }
    let names = wanted.names.iter().map(|named| named.name.clone());
    let names: Vec<_> = names.collect();
    let mut choices = Choices::update(locked.clone(), &names, raised, &wanted.accepted);
    let scope = scope(lock, &programs, &mut choices).map_err(UpdateError::Packages)?;
    let is_unknown = |name: &&String| !scope.fetched.iter().any(|package| package.name == **name);
    if let Some(name) = names.iter().find(is_unknown) {
        return Err(UpdateError::Unknown(name.clone()));
    }
    Ok(Update {
        scope,
        locked,
        manifests,
        choices,
    })
}

/// What an update is about.
struct Scope {
    /// The folder with `asterion.lock`.
    lock: PathBuf,
    /// The packages from Git of every program that uses this file.
    fetched: Vec<Fetched>,
    /// These programs, in their order.
    programs: Vec<Updated>,
}

/// The problem of a workspace whose packages need two commits of one package, or versions of it
/// that do not fit together, if the program at `path` is in such a workspace.
pub(crate) fn sharing_problem(path: &Path) -> Option<PackageError> {
    let programs = workspace::sharing(path).ok()?;
    // A package on its own has nothing to disagree with.
    if programs.len() < 2 {
        return None;
    }
    let lock = workspace::lock_folder(path).ok()?;
    let mut choices = Choices::new(lock::entries(&lock).ok()?, Keep::Always);
    let problem = scope(lock, &programs, &mut choices).err()?;
    let is_this = matches!(
        problem,
        PackageError::Workspace(WorkspaceError::TwoCommits { .. }) | PackageError::Disagree(_)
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

/// Finds the packages from Git of all programs that share the `asterion.lock` in the folder
/// `lock`, and so one commit of each package (PKG-04).
fn scope(
    lock: PathBuf,
    programs: &[PathBuf],
    choices: &mut Choices,
) -> Result<Scope, PackageError> {
    let mut fetched: Vec<Fetched> = Vec::new();
    let mut updated = Vec::new();
    for (packages, path) in search::all(programs, &lock, choices)?
        .into_iter()
        .zip(programs)
    {
        updated.push(Updated {
            path: path.clone(),
            found: packages.found,
        });
        for package in packages.fetched {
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
    Ok(Scope {
        lock,
        fetched,
        programs: updated,
    })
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
