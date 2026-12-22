//! `asterion build` for an app: one folder with the service and the files of the page (PKG-30).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_compile::Library;

use crate::build::app::{self, App};
use crate::build::record::File;
use crate::build::target::{self, Target};
use crate::build::{self, native, record};
use crate::disk;
use crate::packages::manifest;
use crate::packages::search::targets::Purpose;

/// Builds the service of `app` in its own package, for the machine of `asked` or for this one. Gives
/// the executable. `None` after its problems were shown.
pub(crate) fn service(
    app: &App,
    asked: Option<Target>,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<Option<PathBuf>> {
    match target::chosen(&app.service, asked, Purpose::Program, err)? {
        Some(Target::Native(machine)) => native::built(&app.service, machine, library, err),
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
        Ok(Some(app)) => build(&app, target, &Library::new(), err).map(Some),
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
    if build::run(&app.page, library, err)? != ExitCode::SUCCESS {
        return Ok(ExitCode::FAILURE);
    }
    let Some(made) = service(app, target, library, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let to = app.root.join("dist");
    let page = to.join("page");
    disk::remove_folder(&page)?;
    copy_page(app, &page)?;
    let name = name_of(&app.service)?;
    let service = to.join(&name);
    if disk::is_folder(&service) {
        disk::remove_folder(&service)?;
    }
    disk::write_executable(&service, &disk::read(&made)?)?;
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

/// Copies the files of the page into `to`.
fn copy_page(app: &App, to: &Path) -> io::Result<()> {
    for file in page_files(app)? {
        disk::write(&to.join(&file.name), &file.content)?;
    }
    Ok(())
}

/// The files of the page of `app`, which was built, by their names from its folder.
pub(crate) fn page_files(app: &App) -> io::Result<Vec<File>> {
    let mut files = vec![File {
        name: "index.html".to_owned(),
        content: disk::read(&app.page.join("index.html"))?,
    }];
    for file in build_files(&app.page.join("dist"))? {
        files.push(File {
            name: format!("dist/{}", file.name),
            content: file.content,
        });
    }
    for asset in &app.assets {
        let from = app.page.join(asset);
        let found = if disk::is_file(&from) {
            vec![from]
        } else {
            disk::all_files(&from)?
        };
        for file in found {
            let name = file.strip_prefix(&app.page).unwrap_or(&file);
            files.push(File {
                name: name.to_string_lossy().into_owned(),
                content: disk::read(&file)?,
            });
        }
    }
    Ok(files)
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
