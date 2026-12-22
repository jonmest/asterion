//! `asterion test`

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::Library;

use crate::build::foreign::{self, Wanted};
use crate::build::starts;
use crate::changes;
use crate::program;
use crate::run::{self, Replace};
use crate::text;

/// Runs all tests of the program at `path`. They print their results themselves.
pub(crate) fn run(
    path: &Path,
    library: &Library,
    replace: Replace,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let compiled = program::compile_tests(path, library, err)?;
    if let Some(compiled) = compiled
        .as_ref()
        .filter(|compiled| compiled.compilation.program.is_some())
    {
        changes::api::warn(path, &compiled.compilation.apis, err)?;
    }
    let Some((Some(program), places)) =
        compiled.map(|compiled| (compiled.compilation.program, compiled.places))
    else {
        return Ok(ExitCode::FAILURE);
    };
    let program = program.for_tests();
    if let Some(problem) = starts::only_native(&program, library) {
        writeln!(err, "error: {problem}")?;
        return Ok(ExitCode::FAILURE);
    }
    let functions = program.foreign.iter().map(|function| Wanted {
        name: &function.name,
        file: &function.file,
        package: function.package,
    });
    if !foreign::has_foreign_files(functions, &places, err)? {
        return Ok(ExitCode::FAILURE);
    }
    let code = asterion_js::tests(&program, &foreign::addresses(&places)?);
    run::run_with_node(&code, &[], text::color_variable(), replace, err)
}
