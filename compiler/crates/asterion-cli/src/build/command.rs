//! `asterion build` for the browser.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::PackageTarget;
use asterion_core::FoundBy;

use crate::build::dist;
use crate::build::foreign::{self, Wanted};
use crate::build::page;
use crate::build::record::{Build, File, Library, Made};
use crate::changes;
use crate::disk::{self, Use};
use crate::program::{self, Compiled, Place, Session};
use crate::text;

/// What a build is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Aim {
    /// To be used by others, so nothing of the work on it is left in it (PRG-77).
    Finished,
    /// To look at it during the work, as `asterion dev` does.
    Working,
}

/// Writes the program at `path` as a JavaScript module that a page can load: `dist/main.js`,
/// with the files of foreign code in `dist/foreign`, and a `dist/index.html` if the package has no
/// page of its own (PKG-21). The
/// foreign code of a dependency `ui` is in `dist/foreign-ui`. `dist/build.json` says what went into
/// the build (PKG-19). If `path` is a single file, `dist` is next to it.
pub(crate) fn run(
    path: &Path,
    library: &Session,
    aim: Aim,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(mut compiled) = program::compile(path, Some(PackageTarget::Browser), library, err)?
    else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(program) = compiled.compilation.program.take() else {
        return Ok(ExitCode::FAILURE);
    };
    if text::refuses_unfinished(&compiled.compilation, aim, err)? {
        return Ok(ExitCode::FAILURE);
    }
    changes::api::warn(path, &compiled.compilation.apis, err)?;
    changes::proto::warn(path, err)?;
    let program = program.with_keys_found_by(FoundBy::Order).for_main();
    let places = &compiled.places;
    let folders = places.iter().enumerate();
    let folders: Vec<_> = folders.map(|(index, place)| folder(index, place)).collect();
    let addresses: Vec<_> = folders
        .iter()
        .map(|folder| format!("./{folder}/"))
        .collect();
    let Some(code) = asterion_js::start(&program, &addresses) else {
        return text::no_main(path, err);
    };
    let functions = program.foreign.iter().map(|function| Wanted {
        name: &function.name,
        file: &function.file,
        package: function.package,
    });
    if !foreign::has_foreign_files(functions.clone(), places, err)? {
        return Ok(ExitCode::FAILURE);
    }
    let mut foreign = Vec::new();
    for function in functions {
        let content = function.read(places)?;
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
    let Some(locked) = dist::locked(path, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let library = Library::new().with(&[asterion_js::runtime().as_bytes()]);
    let build = Build {
        compiled,
        target: PackageTarget::Browser.name(),
        library: &library,
        locked: &locked,
        foreign,
        read: &[],
        image: None,
        made: &made,
    };
    let to = folder.join("dist");
    dist::write(&to, &build, Use::Reading)?;
    writeln!(err, "wrote {}", to.join("main.js").display())?;
    writeln!(err, "{}", text::uses(&compiled.compilation))?;
    Ok(ExitCode::SUCCESS)
}

/// The files that the build makes besides the foreign code, for the package in `folder` with the
/// name `name`.
fn made(folder: &Path, name: Option<&str>, code: String) -> Vec<Made> {
    let mut made = vec![File {
        name: "main.js".to_owned(),
        content: code.into_bytes(),
    }];
    // A package with its own page keeps it (PKG-21).
    if !disk::is_file(&folder.join("index.html")) {
        made.push(File {
            name: "index.html".to_owned(),
            content: page::index(name).into_bytes(),
        });
    }
    made.into_iter().map(Made::new).collect()
}

/// The folder in `dist` for the foreign code of the package at `index`.
fn folder(index: usize, place: &Place) -> String {
    match &place.name {
        Some(name) if index > 0 => format!("foreign-{name}"),
        Some(_) | None => "foreign".to_owned(),
    }
}
