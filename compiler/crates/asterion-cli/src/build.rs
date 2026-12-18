//! `asterion build`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::{disk, program};

/// Writes the program at `path` as a JavaScript module that a page or Node can load: `dist/main.js`,
/// with the files of foreign code in `dist/foreign`, and a `dist/package.json` for Node. If `path` is a single file, `dist` is next to it.
pub(crate) fn run(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let compiled = program::compile(path, err)?;
    let Some(program) = compiled.and_then(|compilation| compilation.program) else {
        return Ok(ExitCode::FAILURE);
    };
    let program = program.for_main();
    let Some(code) = asterion_js::start(&program, "./foreign/") else {
        return program::no_main(path, err);
    };
    let functions = program.foreign.iter();
    let functions = functions.map(|function| (&*function.name, &*function.file));
    if !program::has_foreign_files(path, functions, err)? {
        return Ok(ExitCode::FAILURE);
    }
    let from = program::folder(path);
    let to = if path.is_dir() { path } else { &from }.join("dist");
    for function in &program.foreign {
        let content = disk::read(&from.join(&function.file))?;
        disk::write(&to.join("foreign").join(&function.file), &content)?;
    }
    // Tells Node that the files are modules, whatever a `package.json` further up says.
    disk::write(&to.join("package.json"), b"{ \"type\": \"module\" }\n")?;
    let main = to.join("main.js");
    disk::write(&main, code.as_bytes())?;
    writeln!(err, "wrote {}", main.display())?;
    Ok(ExitCode::SUCCESS)
}
