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
use crate::disk::{self, Use};
use crate::packages::manifest;
use crate::text;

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
    let start = match target {
        Target::Native(_) => {
            disk::write_inside(&to, &name, &disk::read(&made)?, Use::Running)?;
            format!("./{name}")
        }
        Target::JavaScript => {
            if disk::is_file(&service) {
                disk::remove(&service)?;
            }
            let files = build_files(&app.service.join("dist"), Files::Node)?;
            copy(&files, &service)?;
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
    for file in build_files(&app.page.join("dist"), Files::Browser)? {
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
        let name = file.strip_prefix(&app.page).unwrap_or(file);
        files.push(File {
            name: name.to_string_lossy().into_owned(),
            content: disk::read_inside(&app.page, file)?,
        });
    }
    Ok(Page {
        files,
        from,
        hidden,
    })
}

/// Who loads the files of a build.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Files {
    Browser,
    /// With `package.json`, which tells Node that they are modules, and without the page that a
    /// build adds.
    Node,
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
