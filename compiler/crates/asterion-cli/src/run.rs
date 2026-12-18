//! `asterion run`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::program::{self, Wanted};

/// Runs the program at `path` with `arguments` (PRG-12), and ends with its exit code (PRG-05).
pub(crate) fn run(path: &Path, arguments: &[String], err: &mut impl Write) -> io::Result<ExitCode> {
    let compiled = program::compile(path, err)?;
    let Some((Some(program), places)) =
        compiled.map(|compiled| (compiled.compilation.program, compiled.places))
    else {
        return Ok(ExitCode::FAILURE);
    };
    let program = program.for_main();
    let functions = program.foreign.iter().map(|function| Wanted {
        name: &function.name,
        file: &function.file,
        package: function.package,
    });
    if !program::has_foreign_files(functions, &places, err)? {
        return Ok(ExitCode::FAILURE);
    }
    match asterion_js::start(&program, &program::addresses(&places)?) {
        Some(code) => program::run_with_node(&code, arguments, err),
        None => program::no_main(path, err),
    }
}
