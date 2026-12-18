//! `asterion build`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::disk;
use crate::program::{self, Place, Wanted};

/// Writes the program at `path` as a JavaScript module that a page or Node can load: `dist/main.js`,
/// with the files of foreign code in `dist/foreign`, and a `dist/package.json` for Node. The
/// foreign code of a dependency `ui` is in `dist/foreign-ui`. If `path` is a single file, `dist` is
/// next to it.
pub(crate) fn run(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let compiled = program::compile(path, err)?;
    let Some((Some(program), places)) =
        compiled.map(|compiled| (compiled.compilation.program, compiled.places))
    else {
        return Ok(ExitCode::FAILURE);
    };
    let program = program.for_main();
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
    if !program::has_foreign_files(functions.clone(), &places, err)? {
        return Ok(ExitCode::FAILURE);
    }
    let next_to = places.first().map_or(path, |place| &place.foreign);
    let to = if path.is_dir() { path } else { next_to }.join("dist");
    for function in functions {
        let content = disk::read(&function.path(&places))?;
        let folder = folders.get(function.package).or(folders.first());
        let folder = to.join(folder.map_or("foreign", String::as_str));
        disk::write(&folder.join(function.file), &content)?;
    }
    // Tells Node that the files are modules, whatever a `package.json` further up says.
    disk::write(&to.join("package.json"), b"{ \"type\": \"module\" }\n")?;
    let main = to.join("main.js");
    disk::write(&main, code.as_bytes())?;
    writeln!(err, "wrote {}", main.display())?;
    Ok(ExitCode::SUCCESS)
}

/// The folder in `dist` for the foreign code of the package at `index`.
fn folder(index: usize, place: &Place) -> String {
    match &place.name {
        Some(name) if index > 0 => format!("foreign-{name}"),
        Some(_) | None => "foreign".to_owned(),
    }
}
