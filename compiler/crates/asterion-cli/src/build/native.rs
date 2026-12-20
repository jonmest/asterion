//! `asterion build`, `run`, and `test` with `--target native`: a static executable for x86-64
//! Linux, made from the start program of the runtime library and the compiled program
//! (`design/decisions/0029-the-native-spine.md`).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use asterion_compile::{Library, Program};
use asterion_mir_counts::Slip;
use asterion_mir_verify::Stage;
use asterion_span::{FileId, UnorderedSet};

use crate::disk;
use crate::program;

use super::starts::{self, Start};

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
/// that leaves one alive fails. It also marks each object and keeps freed ones, so that a count
/// that is one too low stops the test (`ASTERION_CHECK_OBJECTS=2`).
pub(crate) fn test(path: &Path, library: &Library, err: &mut impl Write) -> io::Result<ExitCode> {
    let Some(Executable { bytes, .. }) = executable(path, library, Purpose::Tests, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    start(&bytes, &[], Objects::Checked)
}

/// Whether the runtime library checks the objects: it fails if one is left alive, and stops when
/// a count changes after its object was freed.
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
        command.env("ASTERION_CHECK_OBJECTS", "2");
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
    let standard = standard_files(&program, library);
    let Some(image) = image(&program, &standard, err)? else {
        return Ok(None);
    };
    let Some(start) = runtime(starts::needed(&program), err)? else {
        return Ok(None);
    };
    let bytes = asterion_codegen_native::executable(&start, &image);
    Ok(Some(Executable {
        bytes,
        name: name.unwrap_or_else(|| "main".to_owned()),
    }))
}

/// The files of the program that belong to the standard library.
fn standard_files(program: &Program, library: &Library) -> UnorderedSet<FileId> {
    let mut files = UnorderedSet::default();
    let mut add = |file: FileId| {
        if library.module_of(file).is_some() {
            files.insert(file);
        }
    };
    for function in &program.functions {
        add(function.id.file);
    }
    for declared in &program.declared.types {
        add(declared.id.file);
    }
    for declared in &program.declared.functions {
        add(declared.id.file);
    }
    files
}

/// The image of the compiled program, or `None` after its problem was shown.
fn image(
    program: &Program,
    standard: &UnorderedSet<FileId>,
    err: &mut impl Write,
) -> io::Result<Option<Vec<u8>>> {
    if disk::variable("ASTERION_DEBUG_CORE").is_some() {
        writeln!(err, "{program}")?;
    }
    let Some(mir) = mir(program, standard, err)? else {
        return Ok(None);
    };
    if disk::variable("ASTERION_DEBUG_SIZE").is_some() {
        match asterion_codegen_native::size(&mir) {
            Ok(size) => writeln!(
                err,
                "native code: {} blocks, {} instructions",
                size.blocks, size.instructions
            )?,
            Err(problem) => writeln!(err, "error: the compiler made a mistake: {problem}")?,
        }
    }
    if disk::variable("ASTERION_DEBUG_CLIF").is_some() {
        match asterion_codegen_native::clif(&mir) {
            Ok(text) => writeln!(err, "{text}")?,
            Err(problem) => writeln!(err, "error: the compiler made a mistake: {problem}")?,
        }
    }
    match asterion_codegen_native::compile(&mir) {
        Ok(image) => {
            if disk::variable("ASTERION_DEBUG_SIZE").is_some() {
                writeln!(err, "native image: {} bytes", image.len())?;
            }
            Ok(Some(image))
        }
        Err(problem) => {
            writeln!(err, "error: the compiler made a mistake: {problem}")?;
            Ok(None)
        }
    }
}

/// MIR with reference counts, checked after each step unless `ASTERION_CHECK_MIR=0`, or `None`
/// after the problem was shown.
fn mir(
    program: &Program,
    standard: &UnorderedSet<FileId>,
    err: &mut impl Write,
) -> io::Result<Option<asterion_mir::Program>> {
    let check = checks_mir();
    let mir = match asterion_mir_lower::lower_with_standard(program, standard) {
        Ok(mir) => mir,
        Err(problem) => {
            writeln!(err, "error: {problem}")?;
            return Ok(None);
        }
    };
    if check && !verified(&mir, Stage::Lowered, err)? {
        return Ok(None);
    }
    let mut mir = asterion_mir_counts::add_counts(mir);
    if let Some(slip) = slip() {
        asterion_mir_counts::make_slip(&mut mir, slip);
    }
    let mir = asterion_mir_counts::release_early(mir);
    let mir = asterion_mir_counts::remove_copies(mir);
    let mir = asterion_mir_counts::remove_borrowed_counts(mir);
    let mir = asterion_mir_counts::reuse_in_place(mir);
    if check && !verified(&mir, Stage::Counted, err)? {
        return Ok(None);
    }
    if disk::variable("ASTERION_DEBUG_MIR").is_some() {
        write!(err, "{mir}")?;
    }
    Ok(Some(mir))
}

/// Whether MIR is checked (ARC-19): unless `ASTERION_CHECK_MIR=0`. The check takes less than one
/// percent of the time of a native build, and it stops a mistake of the compiler in the counts
/// before it becomes a program that crashes.
fn checks_mir() -> bool {
    disk::variable("ASTERION_CHECK_MIR").is_none_or(|value| value != "0")
}

/// Whether the check of MIR finds nothing, after showing what it found.
fn verified(mir: &asterion_mir::Program, stage: Stage, err: &mut impl Write) -> io::Result<bool> {
    let mistakes = asterion_mir_verify::verify(mir, stage);
    if mistakes.is_empty() {
        return Ok(true);
    }
    let after = match stage {
        Stage::Lowered => "after the lowering",
        Stage::Counted => "after adding reference counts",
    };
    writeln!(
        err,
        "error: the compiler made a mistake: the check of MIR {after} found:"
    )?;
    for mistake in mistakes {
        writeln!(err, "  {mistake}")?;
    }
    if disk::variable("ASTERION_DEBUG_MIR").is_some() {
        write!(err, "{mir}")?;
    } else {
        writeln!(
            err,
            "  `ASTERION_DEBUG_MIR=1` prints this MIR with the numbers of its statements"
        )?;
    }
    Ok(false)
}

/// A mistake in the counts that a test makes on purpose with `ASTERION_COUNT_SLIP`, to show that
/// the checks find it. Only a debug build of `asterion` reads it.
fn slip() -> Option<Slip> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let value = disk::variable("ASTERION_COUNT_SLIP")?;
    match value.to_str()? {
        "leave-out-release" => Some(Slip::LeaveOutRelease),
        "add-release" => Some(Slip::AddRelease),
        "leave-out-release-on-panic" => Some(Slip::LeaveOutReleaseOnPanic),
        _ => None,
    }
}

/// The start program of the runtime library: the file that `ASTERION_RUNTIME` names, or the one
/// next to `asterion` that the program needs.
fn runtime(start: Start, err: &mut impl Write) -> io::Result<Option<Vec<u8>>> {
    let path = match disk::variable("ASTERION_RUNTIME") {
        Some(path) => PathBuf::from(path),
        None => disk::next_to_self(start.file())?,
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
