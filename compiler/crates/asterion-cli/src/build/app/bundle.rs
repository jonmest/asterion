//! `asterion build` for an app: one folder with the service and the files of the page (PKG-30).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_codegen_native::Machine;
use asterion_compile::Library;

use crate::build::app::{self, App};
use crate::build::record::File;
use crate::build::target::{self, Target};
use crate::build::{self, Aim, native, record};
use crate::disk::{self, Use};
use crate::packages::manifest;
use crate::packages::search::targets::Purpose;
use crate::text;

/// The machine that the service of `app` is built for: the one of `asked`, or this one. `None` after
/// the problem was shown.
pub(crate) fn service_target(
    app: &App,
    asked: Option<Target>,
    err: &mut impl Write,
) -> io::Result<Option<Machine>> {
    match target::chosen(&app.service, asked, Purpose::Program, err)? {
        Some(Target::Native(machine)) => Ok(Some(machine)),
        Some(Target::Browser) => {
            writeln!(
                err,
                "{}: the service of an app is a native program",
                app.service.display()
            )?;
            Ok(None)
        }
        None => Ok(None),
    }
}

/// Builds the app in the folder `path`, with its service for the machine of `target`, or for this
/// one. `None` if there is no app there.
pub(crate) fn build_at(
    path: &Path,
    target: Option<Target>,
    err: &mut impl Write,
) -> io::Result<Option<ExitCode>> {
    match app::at(path) {
        Ok(None) => Ok(None),
        Ok(Some(app)) => build(&app, target, &Library::for_few(), err).map(Some),
        Err(error) => {
            writeln!(err, "{error}")?;
            Ok(Some(ExitCode::FAILURE))
        }
    }
}

/// Builds `app`, and writes the folder `dist` of its workspace.
fn build(
    app: &App,
    target: Option<Target>,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    if let Err(error) = app.check() {
        writeln!(err, "{error}")?;
        return Ok(ExitCode::FAILURE);
    }
    if build::run(&app.page, library, Aim::Finished, err)? != ExitCode::SUCCESS {
        return Ok(ExitCode::FAILURE);
    }
    let Some(machine) = service_target(app, target, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(made) = native::built(&app.service, machine, library, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let to = app.root.join("dist");
    // This folder can come from a stranger, so nothing in it is removed or written through a link.
    let page = disk::inside(&to, "page")?;
    disk::remove_folder(&page)?;
    let files = self::page(app)?;
    text::say_left_out(&files.hidden, err)?;
    copy(&files.files, &page)?;
    let name = name_of(&app.service)?;
    let service = to.join(&name);
    if disk::is_folder(&service) {
        disk::remove_folder(&service)?;
    }
    disk::write_inside(&to, &name, &disk::read(&made)?, Use::Running)?;
    writeln!(err, "wrote {}", service.display())?;
    writeln!(err, "wrote {}", page.display())?;
    writeln!(
        err,
        "start it in {} with {}=127.0.0.1:8080 {}=page ./{name}",
        to.display(),
        app.address,
        app.files
    )?;
    Ok(ExitCode::SUCCESS)
}

/// The name of the package in `folder`, which was built.
fn name_of(folder: &Path) -> io::Result<String> {
    let text = disk::read(&folder.join(manifest::FILE))?;
    let manifest = manifest::parse(&String::from_utf8_lossy(&text));
    manifest
        .map(|manifest| manifest.name)
        .map_err(|error| io::Error::other(error.to_string()))
}

/// Writes `files` into the folder `to`.
fn copy(files: &[File], to: &Path) -> io::Result<()> {
    for file in files {
        disk::write_inside(to, &file.name, &file.content, Use::Reading)?;
    }
    Ok(())
}

/// The files of the page of an app.
pub(crate) struct Page {
    /// Their names from the folder of the page, and what is in them.
    pub(crate) files: Vec<File>,
    /// Where those are that the build did not make.
    pub(crate) from: Vec<PathBuf>,
    /// The files and folders in `assets` that were left out, because their names start with `.`.
    pub(crate) hidden: Vec<PathBuf>,
}

/// The files of the page of `app`, which was built.
pub(crate) fn page(app: &App) -> io::Result<Page> {
    let mut files = Vec::new();
    for file in build_files(&app.page.join("dist"))? {
        files.push(File {
            name: format!("dist/{}", file.name),
            content: file.content,
        });
    }
    let mut from = vec![app.page.join("index.html")];
    let mut hidden = Vec::new();
    for asset in &app.assets {
        let found = disk::taken(&app.page.join(asset))?;
        from.extend(found.files);
        hidden.extend(found.hidden);
    }
    for file in &from {
        files.push(File {
            name: disk::name_inside(&app.page, file)?,
            content: disk::read_inside(&app.page, file)?,
        });
    }
    Ok(Page {
        files,
        from,
        hidden,
    })
}

/// The files that the build in `from` wrote.
fn build_files(from: &Path) -> io::Result<Vec<File>> {
    let written = disk::read(&from.join(record::FILE))?;
    let mut found = Vec::new();
    for file in record::files_of(&String::from_utf8_lossy(&written)) {
        found.push(File {
            content: disk::read(&from.join(&file.name))?,
            name: file.name,
        });
    }
    Ok(found)
}
