//! `asterion build`, `run`, and `test` with `--target native`: a static executable for x86-64
//! Linux, made from the start program of the runtime library and the compiled program
//! (`design/decisions/0029-the-native-spine.md`).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use asterion_compile::{Library, Program};

use crate::disk;
use crate::program;

/// What the build of an executable is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// It runs `main`.
    Main,
    /// It runs the tests.
    Tests,
}

/// Writes the executable of the program at `path` into `dist`, named after the package.
pub(crate) fn build(path: &Path, library: &Library, err: &mut impl Write) -> io::Result<ExitCode> {
    let Some(Executable { bytes, name }) = executable(path, library, Purpose::Main, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let folder = if disk::is_folder(path) {
        path.to_owned()
    } else {
        path.parent().map_or_else(PathBuf::new, Path::to_owned)
    };
    let to = folder.join("dist").join(name);
    disk::write_executable(&to, &bytes)?;
    writeln!(err, "wrote {}", to.display())?;
    Ok(ExitCode::SUCCESS)
}

/// Runs the program at `path` with `arguments`, and ends with its exit code (PRG-05).
pub(crate) fn run(path: &Path, arguments: &[String], err: &mut impl Write) -> io::Result<ExitCode> {
    let library = Library::new();
    let Some(Executable { bytes, .. }) = executable(path, &library, Purpose::Main, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    start(&bytes, arguments, Objects::Unchecked)
}

/// Runs the tests of the program at `path`. The runtime library counts the objects, and a test
/// that leaves one alive fails.
pub(crate) fn test(path: &Path, library: &Library, err: &mut impl Write) -> io::Result<ExitCode> {
    let Some(Executable { bytes, .. }) = executable(path, library, Purpose::Tests, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    start(&bytes, &[], Objects::Checked)
}

/// Whether the runtime library counts the objects that are alive, and fails if one is left.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Objects {
    Checked,
    Unchecked,
}

/// Runs an executable from a temporary file, and removes the file when it ends.
fn start(bytes: &[u8], arguments: &[String], objects: Objects) -> io::Result<ExitCode> {
    let file = disk::temporary_executable("asterion-native", bytes)?;
    let mut command = Command::new(&file);
    command.args(arguments);
    if objects == Objects::Checked {
        command.env("ASTERION_CHECK_OBJECTS", "1");
    }
    let status = command.status();
    disk::remove(&file)?;
    let code = status?.code().map(u8::try_from);
    Ok(code
        .and_then(Result::ok)
        .map_or(ExitCode::FAILURE, ExitCode::from))
}

/// An executable, and the name of its file.
struct Executable {
    bytes: Vec<u8>,
    name: String,
}

/// The executable of a program, or `None` after the problems were shown.
fn executable(
    path: &Path,
    library: &Library,
    purpose: Purpose,
    err: &mut impl Write,
) -> io::Result<Option<Executable>> {
    let compiled = match purpose {
        Purpose::Main => program::compile(path, library, err)?,
        Purpose::Tests => program::compile_tests(path, library, err)?,
    };
    let Some(mut compiled) = compiled else {
        return Ok(None);
    };
    let Some(program) = compiled.compilation.program.take() else {
        return Ok(None);
    };
    let name = compiled.places.first().and_then(|place| place.name.clone());
    let program = match purpose {
        Purpose::Main if program.main.is_none() => {
            program::no_main(path, err)?;
            return Ok(None);
        }
        Purpose::Main => program.for_main(),
        Purpose::Tests => program.for_tests(),
    };
    let Some(image) = image(&program, err)? else {
        return Ok(None);
    };
    let Some(start) = runtime(err)? else {
        return Ok(None);
    };
    let bytes = asterion_codegen_native::executable(&start, &image);
    Ok(Some(Executable {
        bytes,
        name: name.unwrap_or_else(|| "main".to_owned()),
    }))
}

/// The image of the compiled program, or `None` after its problem was shown.
fn image(program: &Program, err: &mut impl Write) -> io::Result<Option<Vec<u8>>> {
    if disk::variable("ASTERION_DEBUG_CORE").is_some() {
        writeln!(err, "{program}")?;
    }
    let mir = match asterion_mir::lower(program) {
        Ok(mir) => {
            let mir = asterion_mir::add_counts(mir);
            if disk::variable("ASTERION_DEBUG_MIR").is_some() {
                writeln!(err, "{mir:#?}")?;
            }
            mir
        }
        Err(problem) => {
            writeln!(err, "error: {problem}")?;
            return Ok(None);
        }
    };
    match asterion_codegen_native::compile(&mir) {
        Ok(image) => Ok(Some(image)),
        Err(problem) => {
            writeln!(err, "error: the compiler made a mistake: {problem}")?;
            Ok(None)
        }
    }
}

/// The start program of the runtime library: the file that `ASTERION_RUNTIME` names, or
/// `asterion-start` next to `asterion`.
fn runtime(err: &mut impl Write) -> io::Result<Option<Vec<u8>>> {
    let path = match disk::variable("ASTERION_RUNTIME") {
        Some(path) => PathBuf::from(path),
        None => disk::next_to_self("asterion-start")?,
    };
    match disk::read(&path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) => {
            writeln!(
                err,
                "error: cannot read the runtime library of the native target at {}: {error}\n  \
                 `just runtime` builds it",
                path.display()
            )?;
            Ok(None)
        }
    }
}
