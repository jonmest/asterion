//! `asterion build` for an app: one folder with the service and the files of the page (PKG-30).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_codegen_native::Machine;
use asterion_compile::Library;

use crate::build::app::{self, App};
use crate::build::record::File;
use crate::build::target::Target;
use crate::build::{self, native, record};
use crate::disk;
use crate::packages::manifest;

/// What the service of an app is compiled to where nothing else is asked for: an executable for this
/// machine if `asterion` can build one here.
pub(crate) fn usual_target() -> Target {
    match Machine::here() {
        Some(machine) if native::is_available(machine) => Target::Native(machine),
        _ => Target::JavaScript,
    }
}

/// Builds the service of `app` in its own package. Gives what runs it: the executable, or the
/// JavaScript for Node. `None` after its problems were shown.
pub(crate) fn service(
    app: &App,
    target: Target,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<Option<PathBuf>> {
    match target {
        Target::Native(machine) => native::built(&app.service, machine, library, err),
        Target::JavaScript => {
            let is_built = build::run(&app.service, library, err)? == ExitCode::SUCCESS;
            Ok(is_built.then(|| app.service.join("dist/main.js")))
        }
    }
}

/// Builds the app in the folder `path`, with its service for `target`, or for the
/// usual one. `None` if there is no app there.
pub(crate) fn build_at(
    path: &Path,
    target: Option<Target>,
    err: &mut impl Write,
) -> io::Result<Option<ExitCode>> {
    match app::at(path) {
        Ok(None) => Ok(None),
        Ok(Some(app)) => {
            let target = target.unwrap_or_else(usual_target);
            build(&app, target, &Library::new(), err).map(Some)
        }
        Err(error) => {
            writeln!(err, "{error}")?;
            Ok(Some(ExitCode::FAILURE))
        }
    }
}

/// Builds `app`, and writes the folder `dist` of its workspace.
fn build(
    app: &App,
    target: Target,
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
    let start = match target {
        Target::Native(_) => {
            disk::write_executable(&service, &disk::read(&made)?)?;
            format!("./{name}")
        }
        Target::JavaScript => {
            if disk::is_file(&service) {
                disk::remove(&service)?;
            }
            copy_build(&app.service.join("dist"), &service, Files::Node)?;
            format!("node {name}/main.js")
        }
    };
    writeln!(err, "wrote {}", service.display())?;
    writeln!(err, "wrote {}", page.display())?;
    writeln!(
        err,
        "start it in {} with {}=127.0.0.1:8080 {}=page {start}",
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
    for file in build_files(&app.page.join("dist"), Files::Browser)? {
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

/// Who loads the files of a build.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Files {
    Browser,
    /// With `package.json`, which tells Node that they are modules, and without the page that a
    /// build adds.
    Node,
}

/// Copies the files that the build in `from` wrote into `to`.
fn copy_build(from: &Path, to: &Path, files: Files) -> io::Result<()> {
    for file in build_files(from, files)? {
        disk::write(&to.join(&file.name), &file.content)?;
    }
    Ok(())
}

/// The files that the build in `from` wrote.
fn build_files(from: &Path, files: Files) -> io::Result<Vec<File>> {
    let written = disk::read(&from.join(record::FILE))?;
    let other = match files {
        Files::Browser => "package.json",
        Files::Node => "index.html",
    };
    let mut found = Vec::new();
    for file in record::files_of(&String::from_utf8_lossy(&written)) {
        if file.name != other {
            found.push(File {
                content: disk::read(&from.join(&file.name))?,
                name: file.name,
            });
        }
    }
    Ok(found)
}
