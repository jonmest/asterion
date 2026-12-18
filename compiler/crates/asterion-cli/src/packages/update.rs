//! `asterion update`, which moves the packages from Git to the commits that the `asterion.toml`
//! files name, after it compared what they promise (PKG-17).

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::packages::lock::{self, Entry, Fetched, Mode};
use crate::packages::{git, search};
use crate::publish::{self, Comparison, TooLow};

/// Writes the `asterion.lock` of the program at `path` anew. A package that moves to another
/// commit is compared with what it was. If it changed more than its version says, nothing is
/// written, unless its name is in `accepted`.
pub(crate) fn run(
    path: &Path,
    accepted: &[String],
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let packages = match search::find(path) {
        Ok(packages) => packages,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let locked = match lock::entries(path) {
        Ok(locked) => locked,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let mut seen = BTreeSet::new();
    let mut refused = Vec::new();
    for package in &packages.fetched {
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
        }) = moved(package, before, err)?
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
        let TooLow {
            lower,
            higher,
            least,
        } = too_low;
        writeln!(
            err,
            "`{name}` changed more than its version says: with these changes, {higher} after \
             {lower} has to be at least {least}. Nothing was updated. If your code works with \
             the changes, run `asterion update --accept {name}`"
        )?;
    }
    if !refused.is_empty() {
        return Ok(ExitCode::FAILURE);
    }
    if let Err(error) = lock::check(path, &packages.fetched, Mode::Renew) {
        writeln!(err, "{error}")?;
        return Ok(ExitCode::FAILURE);
    }
    Ok(ExitCode::SUCCESS)
}

/// What a move of a package to another commit changes.
struct Moved {
    comparison: Comparison,
    /// Set if the versions of the two commits do not fit the changes.
    too_low: Option<TooLow>,
}

/// Compares a package with what it was at the commit that `asterion.lock` names. `None` if that
/// cannot be done, which is then reported.
fn moved(package: &Fetched, before: &Entry, err: &mut impl Write) -> io::Result<Option<Moved>> {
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
    let earlier = git::folder_in(&checkout, &before.commit);
    let now = publish::state(&package.folder, Mode::Leave, err)?;
    let before = publish::state(&earlier, Mode::Leave, err)?;
    let (Some(now), Some(before)) = (now, before) else {
        return Ok(None);
    };
    // The package can also move back to an older commit, so the versions are checked in their
    // own order, and the changes are listed in the order of the move.
    let too_low = publish::too_low(&now, &before);
    Ok(Some(Moved {
        comparison: publish::compare(&now, &before),
        too_low,
    }))
}
