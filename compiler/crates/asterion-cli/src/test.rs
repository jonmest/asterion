//! `asterion test`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::program;

/// Runs all tests of the program at `path`. They print their results themselves.
pub(crate) fn run(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let compiled = program::compile(path, err)?;
    let Some(program) = compiled.and_then(|compilation| compilation.program) else {
        return Ok(ExitCode::FAILURE);
    };
    let program = program.for_tests();
    let functions = program.foreign.iter();
    let functions = functions.map(|function| (&*function.name, &*function.file));
    if !program::has_foreign_files(path, functions, err)? {
        return Ok(ExitCode::FAILURE);
    }
    let code = asterion_js::tests(&program, &program::address(path)?);
    program::run_with_node(&code, &[], err)
}
