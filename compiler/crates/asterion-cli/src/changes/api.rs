//! `asterion api`: the description of the APIs of a package (PRG-25), the accepted one in
//! `api.lock` (PRG-26), and the warnings of a build about it (PRG-27).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_compile::{ApiChange, ApiChanges, Apis, VersionChange};

use crate::disk;
use crate::program::{self, Session};

/// The file with the accepted APIs, next to `asterion.toml`.
pub(crate) const FILE: &str = "api.lock";

/// The first line of the file.
const HEADER: &str =
    "# Written by `asterion api accept`. `asterion api check` compares the APIs with it.";

/// Writes the description of the APIs of the package at `path`.
pub(crate) fn describe(
    path: &Path,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(apis) = apis_of(path, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    if apis.is_empty() {
        writeln!(err, "the package has no effect with `deriving (Remote)`")?;
    }
    write!(out, "{apis}")?;
    unread(&apis, err)?;
    Ok(ExitCode::SUCCESS)
}

/// Compares the APIs of the package at `path` with its `api.lock`. Fails on every difference.
pub(crate) fn check(
    path: &Path,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(apis) = apis_of(path, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let file = file_of(path);
    if apis.is_empty() && !disk::exists(&file)? {
        writeln!(out, "the package has no effect with `deriving (Remote)`")?;
        return Ok(ExitCode::SUCCESS);
    }
    let Some(accepted) = accepted(&file, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let changes = apis.changes_since(&accepted);
    if changes.is_empty() {
        writeln!(out, "the APIs are the accepted ones in `{FILE}`")?;
        return Ok(ExitCode::SUCCESS);
    }
    report(&changes, out)?;
    if refuse(&changes, err)? {
        return Ok(ExitCode::FAILURE);
    }
    writeln!(out, "`asterion api accept` accepts them")?;
    Ok(ExitCode::FAILURE)
}

/// Writes the APIs of the package at `path` to its `api.lock`, unless older callers cannot use
/// what changed and the version stayed.
pub(crate) fn accept(
    path: &Path,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(apis) = apis_of(path, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    if apis.is_empty() {
        writeln!(
            err,
            "the package has no effect with `deriving (Remote)`, so it has no API to accept"
        )?;
        return Ok(ExitCode::FAILURE);
    }
    let file = file_of(path);
    if disk::exists(&file)? {
        let Some(accepted) = accepted(&file, err)? else {
            return Ok(ExitCode::FAILURE);
        };
        let changes = apis.changes_since(&accepted);
        if refuse(&changes, err)? {
            return Ok(ExitCode::FAILURE);
        }
    }
    disk::replace(&file, &format!("{HEADER}\n{apis}"))?;
    unread(&apis, err)?;
    writeln!(out, "wrote `{FILE}`")?;
    Ok(ExitCode::SUCCESS)
}

/// After a compilation without errors of the package at `path`: a warning for each change of
/// its APIs that older callers cannot use while the version stayed (PRG-27).
pub(crate) fn warn(path: &Path, apis: &Apis, err: &mut impl Write) -> io::Result<()> {
    let file = file_of(path);
    if !disk::exists(&file)? {
        return Ok(());
    }
    let Ok(accepted) = String::from_utf8(disk::read(&file)?) else {
        return writeln!(err, "warning: `{FILE}` is not text (PRG-27)");
    };
    let accepted = match Apis::read(&accepted) {
        Ok(accepted) => accepted,
        Err(error) => return writeln!(err, "warning: `{FILE}` cannot be read: {error} (PRG-27)"),
    };
    let changes = apis.changes_since(&accepted);
    for api in changes.refused() {
        for reason in &api.older {
            writeln!(
                err,
                "warning: an older caller cannot use a change of `{}`, {} (PRG-27): {reason}",
                api.name,
                kept(&api.version)
            )?;
        }
    }
    Ok(())
}

/// The APIs of the package at `path`. `None` if it has errors, which are then shown.
fn apis_of(path: &Path, err: &mut impl Write) -> io::Result<Option<Apis>> {
    let Some(compiled) = program::compile(path, None, &Session::new(), err)? else {
        return Ok(None);
    };
    let compilation = compiled.compilation;
    Ok(compilation.program.is_some().then_some(compilation.apis))
}

fn file_of(path: &Path) -> PathBuf {
    let folder = if disk::is_file(path) {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    folder.join(FILE)
}

/// The APIs in `api.lock`. `None` if there is none, or if it cannot be read, which is then said.
fn accepted(file: &Path, err: &mut impl Write) -> io::Result<Option<Apis>> {
    if !disk::exists(file)? {
        writeln!(
            err,
            "there is no `{FILE}` next to `asterion.toml`: `asterion api accept` writes it"
        )?;
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&disk::read(file)?).into_owned();
    match Apis::read(&text) {
        Ok(accepted) => Ok(Some(accepted)),
        Err(error) => {
            writeln!(
                err,
                "`{FILE}` cannot be read: {error}. Remove it, and `asterion api accept` writes it \
                 anew"
            )?;
            Ok(None)
        }
    }
}

/// Says why the path and the version of APIs cannot be read (PRG-25).
fn unread(apis: &Apis, err: &mut impl Write) -> io::Result<()> {
    for problem in apis.unread() {
        writeln!(
            err,
            "{problem}. `asterion api check` needs `pub fn api() -> Api {{ Api {{ path: \"...\", \
             version: \"...\" }} }}` next to the effect"
        )?;
    }
    Ok(())
}

/// Lists each difference, and what callers of each side can use of it.
fn report(changes: &ApiChanges, out: &mut impl Write) -> io::Result<()> {
    for api in &changes.apis {
        let name = &api.name;
        match &api.version {
            VersionChange::New => writeln!(out, "`{name}` is new:")?,
            VersionChange::Gone => writeln!(out, "`{name}` is gone:")?,
            VersionChange::Same(_) | VersionChange::Changed { .. } | VersionChange::Unknown => {
                writeln!(out, "`{name}` differs from `{FILE}`:")?;
            }
        }
        for line in &api.removed {
            writeln!(out, "  - {}", line.trim_start())?;
        }
        for line in &api.added {
            writeln!(out, "  + {}", line.trim_start())?;
        }
        match &api.version {
            VersionChange::Changed { before, now } if !api.older.is_empty() => {
                writeln!(
                    out,
                    "the version changed from \"{before}\" to \"{now}\", so an older caller gets \
                     `OtherVersion` and loads again instead of meeting these changes:"
                )?;
                list(&api.older, out)?;
            }
            VersionChange::Same(_) | VersionChange::Changed { .. } | VersionChange::Unknown
                if api.older.is_empty() =>
            {
                let text = if api.notices.is_empty() {
                    "an older caller can use these changes, so the version can stay"
                } else {
                    "an older caller can use what the description shows of these changes"
                };
                writeln!(out, "{text}")?;
            }
            // The error says it, or there is nothing to compare with.
            VersionChange::Same(_)
            | VersionChange::Changed { .. }
            | VersionChange::Unknown
            | VersionChange::New
            | VersionChange::Gone => {}
        }
        later(api, out)?;
    }
    Ok(())
}

/// The changes that newer callers cannot use, and those that a person looks at.
fn later(api: &ApiChange, out: &mut impl Write) -> io::Result<()> {
    if !api.newer.is_empty() {
        writeln!(
            out,
            "a newer caller cannot use these changes while a copy of the service is not \
             updated yet, so update the service before its callers:"
        )?;
        list(&api.newer, out)?;
    }
    if !api.notices.is_empty() {
        writeln!(
            out,
            "look at these changes, which the description cannot see:"
        )?;
        list(&api.notices, out)?;
    }
    Ok(())
}

/// Writes an error for each API whose changes older callers cannot use while its version stayed.
/// Whether there is one.
fn refuse(changes: &ApiChanges, err: &mut impl Write) -> io::Result<bool> {
    let mut is_refused = false;
    for api in changes.refused() {
        is_refused = true;
        let name = &api.name;
        writeln!(
            err,
            "error: an older caller cannot use these changes of `{name}`, {}:",
            kept(&api.version)
        )?;
        list(&api.older, err)?;
        if api.version == VersionChange::Gone {
            writeln!(
                err,
                "no version helps a caller of an API that is gone: remove its lines from \
                 `{FILE}` when no caller is left (PRG-26)"
            )?;
        } else {
            writeln!(
                err,
                "change the version in `api`, so that older callers get `OtherVersion` and load \
                 again (PRG-26)"
            )?;
        }
    }
    Ok(is_refused)
}

/// What happened to a version that did not change.
fn kept(version: &VersionChange) -> String {
    match version {
        VersionChange::Same(version) => format!("whose version is still \"{version}\""),
        VersionChange::Unknown => "whose version cannot be read".to_owned(),
        VersionChange::Gone => "which is gone".to_owned(),
        VersionChange::New => "which is new".to_owned(),
        VersionChange::Changed { now, .. } => format!("whose version is \"{now}\" now"),
    }
}

fn list(items: &[String], out: &mut impl Write) -> io::Result<()> {
    for item in items {
        writeln!(out, "  - {item}")?;
    }
    Ok(())
}
