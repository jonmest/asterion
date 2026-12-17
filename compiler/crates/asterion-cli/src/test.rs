//! `asterion test`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use crate::program;

/// Runs all tests of the program at `path`. They print their results themselves.
pub(crate) fn run(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let compiled = program::compile(path, err)?;
    match compiled.and_then(|compilation| compilation.program) {
        Some(program) => program::run_with_node(&asterion_js::tests(&program.for_tests()), err),
        None => Ok(ExitCode::FAILURE),
    }
}
