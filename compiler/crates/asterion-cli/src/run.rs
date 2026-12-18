//! `asterion run`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::program;

/// Runs the program at `path` with `arguments` (PRG-12), and ends with its exit code (PRG-05).
pub(crate) fn run(path: &Path, arguments: &[String], err: &mut impl Write) -> io::Result<ExitCode> {
    let compiled = program::compile(path, err)?;
    let Some(program) = compiled.and_then(|compilation| compilation.program) else {
        return Ok(ExitCode::FAILURE);
    };
    let program = program.for_main();
    let functions = program.foreign.iter();
    let functions = functions.map(|function| (&*function.name, &*function.file));
    if !program::has_foreign_files(path, functions, err)? {
        return Ok(ExitCode::FAILURE);
    }
    match asterion_js::start(&program, &program::address(path)?) {
        Some(code) => program::run_with_node(&code, arguments, err),
        None => program::no_main(path, err),
    }
}
