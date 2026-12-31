//! `asterion api`: the files that connect both sides of the APIs of a package (PRG-25), its APIs in
//! `api.lock` (PRG-26), and the warnings of a build about them (PRG-27).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_compile::{ApiChange, ApiChanges, Apis, VersionChange};

use crate::changes::connections;
use crate::disk;
use crate::program::{self, Session};

/// The file with the accepted APIs, next to `asterion.toml`.
pub(crate) const FILE: &str = "api.lock";

/// The first line of the file.
const HEADER: &str =
    "# Written by `asterion api write`. `asterion api check` compares the APIs with it.";

/// What is said about a package without an API.
const NOTHING: &str = "this package has no API: no file has an effect and `let api: Api`";

/// Writes what connects both sides of the APIs of the package at `path`, and then its APIs to `api.lock`,
/// unless older callers cannot use what changed and the version stayed.
pub(crate) fn write(
    path: &Path,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(files) = connections::differences(path, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let is_changed = files.write(out)?;
    let file = file_of(path);
    if files.count == 0 && !disk::exists(&file)? {
        if !is_changed {
            writeln!(err, "{NOTHING}")?;
        }
        return Ok(if is_changed {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    let Some(apis) = apis_of(path, err)? else {
        writeln!(
            err,
            "`{FILE}` was not written because of these errors: correct them, and run `asterion api write` again"
        )?;
        return Ok(ExitCode::FAILURE);
    };
    match lock(&file, &apis, out, err)? {
        Lock::Refused => return Ok(ExitCode::FAILURE),
        Lock::Written => writeln!(out, "wrote `{FILE}`")?,
        Lock::Same if is_changed => {}
        Lock::Same => writeln!(out, "nothing changed")?,
    }
    Ok(ExitCode::SUCCESS)
}

/// What happened to `api.lock`.
enum Lock {
    Written,
    /// It has the APIs already.
    Same,
    /// It cannot be read, or older callers cannot use a change and the version stayed. Both are said.
    Refused,
}

/// Writes the APIs to `file`, and says what changed.
fn lock(file: &Path, apis: &Apis, out: &mut impl Write, err: &mut impl Write) -> io::Result<Lock> {
    let text = format!("{HEADER}\n{apis}");
    if disk::exists(file)? {
        if compared(file, apis, out, err)?.is_none() {
            return Ok(Lock::Refused);
        }
        if disk::read(file)? == text.as_bytes() {
            return Ok(Lock::Same);
        }
    }
    disk::replace(file, &text)?;
    Ok(Lock::Written)
}

/// Says what changed since the APIs in `file`. `None` if they cannot be read, or if older callers cannot use a
/// change and the version stayed.
fn compared(
    file: &Path,
    apis: &Apis,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<Option<ApiChanges>> {
    let Some(accepted) = accepted(file, err)? else {
        return Ok(None);
    };
    let changes = apis.changes_since(&accepted);
    report(&changes, out)?;
    let is_refused = refuse(&changes, err)?;
    Ok((!is_refused).then_some(changes))
}

/// Compares what connects both sides of the APIs of the package at `path` with its effects, and its APIs
/// with its `api.lock`. Writes nothing, and fails on every difference.
pub(crate) fn check(
    path: &Path,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(files) = connections::differences(path, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    if files.say(err)? {
        writeln!(err, "run `asterion api write`")?;
        return Ok(ExitCode::FAILURE);
    }
    let Some(apis) = apis_of(path, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let file = file_of(path);
    if apis.is_empty() && !disk::exists(&file)? {
        writeln!(out, "{NOTHING}")?;
        return Ok(ExitCode::SUCCESS);
    }
    let Some(changes) = compared(&file, &apis, out, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    if changes.is_empty() {
        writeln!(out, "`{FILE}` is up to date")?;
        return Ok(ExitCode::SUCCESS);
    }
    writeln!(out, "run `asterion api write` to update `{FILE}`")?;
    Ok(ExitCode::FAILURE)
}

/// After a compilation without errors of the package at `path`: a warning for each change of
/// its APIs that older callers cannot use while the version stayed (PRG-27).
pub(crate) fn warn(path: &Path, apis: &Apis, err: &mut impl Write) -> io::Result<()> {
    let file = file_of(path);
    if !disk::exists(&file)? {
        return Ok(());
    }
    let Ok(accepted) = String::from_utf8(disk::read(&file)?) else {
        return writeln!(err, "warning: `{FILE}` is not a text file (PRG-27)");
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
                "warning: older callers will fail because `{}` was changed, {} (PRG-27): {reason}",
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
        writeln!(err, "`{FILE}` is missing: run `asterion api write`")?;
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&disk::read(file)?).into_owned();
    match Apis::read(&text) {
        Ok(accepted) => Ok(Some(accepted)),
        Err(error) => {
            writeln!(
                err,
                "`{FILE}` cannot be read: {error}. Delete it, and run `asterion api write`"
            )?;
            Ok(None)
        }
    }
}

/// Lists each difference, and what callers of each side can use of it.
fn report(changes: &ApiChanges, out: &mut impl Write) -> io::Result<()> {
    for api in &changes.apis {
        let name = &api.name;
        match &api.version {
            VersionChange::New => writeln!(out, "`{name}` is new:")?,
            VersionChange::Gone => writeln!(out, "`{name}` was removed:")?,
            VersionChange::Same(_) | VersionChange::Changed { .. } | VersionChange::Unknown => {
                writeln!(out, "`{name}` was changed:")?;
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
                     `OtherVersion`. Without that, it would fail because of these changes:"
                )?;
                list(&api.older, out)?;
            }
            VersionChange::Same(_) | VersionChange::Changed { .. } | VersionChange::Unknown
                if api.older.is_empty() =>
            {
                let text = if api.notices.is_empty() {
                    "older callers still work, so the version can stay the same"
                } else {
                    "older callers still work with these changes"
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
            "update the service before its callers, because a newer caller does not work with an \
             older service:"
        )?;
        list(&api.newer, out)?;
    }
    if !api.notices.is_empty() {
        writeln!(
            out,
            "check these changes yourself, because `{FILE}` does not show what the code does:"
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
            "error: older callers will fail because `{name}` was changed, {}:",
            kept(&api.version)
        )?;
        list(&api.older, err)?;
        if api.version == VersionChange::Gone {
            writeln!(
                err,
                "delete the lines of `{name}` from `{FILE}` when no program calls it any more (PRG-26)"
            )?;
        } else {
            writeln!(
                err,
                "change the version in `api`, so that older callers get `OtherVersion` instead (PRG-26)"
            )?;
        }
    }
    Ok(is_refused)
}

/// What happened to a version that did not change.
fn kept(version: &VersionChange) -> String {
    match version {
        VersionChange::Same(version) => format!("but its version is still \"{version}\""),
        VersionChange::Unknown => "and its version cannot be read".to_owned(),
        VersionChange::Gone => "and removed".to_owned(),
        VersionChange::New => "and is new".to_owned(),
        VersionChange::Changed { now, .. } => format!("and its version is now \"{now}\""),
    }
}

fn list(items: &[String], out: &mut impl Write) -> io::Result<()> {
    for item in items {
        writeln!(out, "  - {item}")?;
    }
    Ok(())
}
