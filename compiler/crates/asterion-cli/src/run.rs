//! `asterion run`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::program;

/// Runs the program at `path`, and ends with its exit code (PRG-05).
pub(crate) fn run(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let compiled = program::compile(path, err)?;
    let Some(program) = compiled.and_then(|compilation| compilation.program) else {
        return Ok(ExitCode::FAILURE);
    };
    if let Some(code) = asterion_js::start(&program.for_main()) {
        return program::run_with_node(&code, err);
    }
    let path = path.display();
    writeln!(
        err,
        "{path}: a program needs a function `main` in `main.ast`"
    )?;
    Ok(ExitCode::FAILURE)
}
