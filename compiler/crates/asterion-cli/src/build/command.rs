//! `asterion build`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::Library;

use crate::build::page;
use crate::build::record::{self, Build, Earlier, File};
use crate::build::starts;
use crate::changes;
use crate::disk;
use crate::packages::lock::{self, Entry};
use crate::packages::search::{self, PackageError};
use crate::packages::workspace;
use crate::program::{self, Compiled, Place, Wanted};

/// Writes the program at `path` as a JavaScript module that a page or Node can load: `dist/main.js`,
/// with the files of foreign code in `dist/foreign`, a `dist/package.json` for Node, and a
/// `dist/index.html` for a browser if the package has no page of its own (PKG-21). The
/// foreign code of a dependency `ui` is in `dist/foreign-ui`. `dist/build.json` says what went into
/// the build (PKG-19). If `path` is a single file, `dist` is next to it.
pub(crate) fn run(path: &Path, library: &Library, err: &mut impl Write) -> io::Result<ExitCode> {
    let Some(mut compiled) = program::compile(path, library, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(program) = compiled.compilation.program.take() else {
        return Ok(ExitCode::FAILURE);
    };
    changes::api::warn(path, &compiled.compilation.apis, err)?;
    let program = program.for_main();
    if let Some(problem) = starts::only_native(&program, library) {
        writeln!(err, "error: {problem}")?;
        return Ok(ExitCode::FAILURE);
    }
    let places = &compiled.places;
    let folders = places.iter().enumerate();
    let folders: Vec<_> = folders.map(|(index, place)| folder(index, place)).collect();
    let addresses: Vec<_> = folders
        .iter()
        .map(|folder| format!("./{folder}/"))
        .collect();
    let Some(code) = asterion_js::start(&program, &addresses) else {
        return program::no_main(path, err);
    };
    let functions = program.foreign.iter().map(|function| Wanted {
        name: &function.name,
        file: &function.file,
        package: function.package,
    });
    if !program::has_foreign_files(functions.clone(), places, err)? {
        return Ok(ExitCode::FAILURE);
    }
    let mut foreign = Vec::new();
    for function in functions {
        let content = disk::read(&function.path(places))?;
        let folder = folders.get(function.package).or(folders.first());
        let folder = folder.map_or("foreign", String::as_str);
        foreign.push(File {
            name: format!("{folder}/{}", function.file),
            content,
        });
    }
    foreign.sort();
    foreign.dedup();
    write(path, &compiled, &foreign, code, err)
}

/// Writes the files of a build into `dist`. `foreign` are the files of foreign code, by their
/// names there, and `code` is the program.
fn write(
    path: &Path,
    compiled: &Compiled,
    foreign: &[File],
    code: String,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let next_to = compiled.places.first().map_or(path, |place| &place.foreign);
    let folder = if path.is_dir() { path } else { next_to };
    let name = compiled
        .places
        .first()
        .and_then(|place| place.name.as_deref());
    let made = made(folder, name, code);
    let locked = match locked(path) {
        Ok(locked) => locked,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let build = Build {
        compiled,
        locked: &locked,
        foreign,
        made: &made,
    };
    let to = folder.join("dist");
    remove_old(&to, foreign.iter().chain(&made))?;
    for file in foreign.iter().chain(&made) {
        disk::write(&to.join(&file.name), &file.content)?;
    }
    disk::write(&to.join(record::FILE), build.written().as_bytes())?;
    writeln!(err, "wrote {}", to.join("main.js").display())?;
    Ok(ExitCode::SUCCESS)
}

/// The files that the build makes besides the foreign code, for the package in `folder` with the
/// name `name`.
fn made(folder: &Path, name: Option<&str>, code: String) -> Vec<File> {
    // Tells Node that the files are modules, whatever a `package.json` further up says.
    let package = b"{ \"type\": \"module\" }\n".to_vec();
    let mut made = vec![
        File {
            name: "main.js".to_owned(),
            content: code.into_bytes(),
        },
        File {
            name: "package.json".to_owned(),
            content: package,
        },
    ];
    // A package with its own page keeps it (PKG-21).
    if !disk::is_file(&folder.join("index.html")) {
        made.push(File {
            name: "index.html".to_owned(),
            content: page::index(name).into_bytes(),
        });
    }
    made
}

/// Removes the files that an earlier build wrote into `to` and that this one does not write, so
/// that the folder is what a first build would give (ARC-25). Other files there are left alone.
fn remove_old<'build>(to: &Path, files: impl Iterator<Item = &'build File>) -> io::Result<()> {
    let Ok(before) = disk::read(&to.join(record::FILE)) else {
        return Ok(());
    };
    let kept: Vec<_> = files.map(|file| file.name.as_str()).collect();
    for Earlier { name, sha256 } in record::files_of(&String::from_utf8_lossy(&before)) {
        // The earlier file can come from anyone. A link in its path would lead out of the folder.
        if kept.contains(&name.as_str()) || goes_through_link(to, &name) {
            continue;
        }
        // Only a file that is still what the earlier build wrote is removed.
        let is_written = disk::read(&to.join(&name)).is_ok_and(|now| lock::hash(&now) == sha256);
        if !is_written {
            continue;
        }
        match disk::remove(&to.join(&name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            Ok(()) | Err(_) => {}
        }
        // The folders that are empty now were made for it.
        let folders = Path::new(&name).ancestors().skip(1);
        let folders = folders.take_while(|folder| !folder.as_os_str().is_empty());
        for folder in folders {
            if disk::remove_empty_folder(&to.join(folder)).is_err() {
                break;
            }
        }
    }
    Ok(())
}

/// Whether a part of the path `name` inside `folder` is a link, or cannot be read.
fn goes_through_link(folder: &Path, name: &str) -> bool {
    let mut path = folder.to_owned();
    Path::new(name).iter().any(|part| {
        path.push(part);
        !matches!(disk::is_link(&path), Ok(false))
    })
}

/// What `asterion.lock` says about the packages from Git that the program at `path` uses. An
/// entry for a package that now comes from a folder, or from another commit, says nothing about
/// this build.
fn locked(path: &Path) -> Result<Vec<Entry>, PackageError> {
    let fetched = search::find(path)?.fetched;
    let folder = workspace::lock_folder(path).map_err(PackageError::Workspace)?;
    let mut entries = lock::entries(&folder).map_err(PackageError::Lock)?;
    let is_used = |entry: &Entry| {
        let mut fetched = fetched.iter();
        fetched.any(|package| package.name == entry.name && package.commit == entry.commit)
    };
    entries.retain(is_used);
    Ok(entries)
}

/// The folder in `dist` for the foreign code of the package at `index`.
fn folder(index: usize, place: &Place) -> String {
    match &place.name {
        Some(name) if index > 0 => format!("foreign-{name}"),
        Some(_) | None => "foreign".to_owned(),
    }
}
