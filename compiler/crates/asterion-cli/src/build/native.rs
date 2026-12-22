//! `asterion build`, `run`, and `test` for a machine: a static executable for Linux on
//! x86-64 or arm64, made from the start program of the runtime library and the compiled program
//! (`design/decisions/0029-the-native-spine.md`).

use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, ExitCode, ExitStatus};

use asterion_codegen_native::Machine;
use asterion_compile::{Library, PackageTarget, Program};
use asterion_mir_counts::Slip;
use asterion_mir_verify::Stage;
use asterion_span::{FileId, UnorderedSet};

use crate::changes::api;
use crate::disk;
use crate::program;
use crate::run::Replace;
use crate::text;

use super::starts::{self, Start};

/// Writes the executable of the program at `path` into `dist`, named after the package.
pub(crate) fn build(
    path: &Path,
    machine: Machine,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let made = built(path, machine, library, err)?;
    Ok(made.map_or(ExitCode::FAILURE, |_| ExitCode::SUCCESS))
}

/// Writes the executable as `build` does, and gives its path. `None` after its problems were shown.
pub(crate) fn built(
    path: &Path,
    machine: Machine,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<Option<PathBuf>> {
    let Some(Executable { bytes, name }) = executable(path, machine, library, Wanted::Build, err)?
    else {
        return Ok(None);
    };
    let folder = if disk::is_folder(path) {
        path.to_owned()
    } else {
        path.parent().map_or_else(PathBuf::new, Path::to_owned)
    };
    let to = folder.join("dist").join(name);
    disk::write_executable(&to, &bytes)?;
    writeln!(err, "wrote {}", to.display())?;
    Ok(Some(to))
}

/// Runs the program at `path` with `arguments`, and ends with its exit code (PRG-05).
pub(crate) fn run(
    path: &Path,
    machine: Machine,
    arguments: &[String],
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let library = Library::new();
    let Some(Executable { bytes, .. }) = executable(path, machine, &library, Wanted::Run, err)?
    else {
        return Ok(ExitCode::FAILURE);
    };
    let how = How {
        objects: Objects::Unchecked,
        replace: Replace::Yes,
    };
    start(&bytes, machine, arguments, how, err)
}

/// Runs the tests of the program at `path`. The runtime library counts the objects, and a test
/// that leaves one alive fails. It also marks each object and keeps freed ones, so that a count
/// that is one too low stops the test (`ASTERION_CHECK_OBJECTS=2`).
pub(crate) fn test(
    path: &Path,
    machine: Machine,
    library: &Library,
    replace: Replace,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(Executable { bytes, .. }) = executable(path, machine, library, Wanted::Test, err)?
    else {
        return Ok(ExitCode::FAILURE);
    };
    let how = How {
        objects: Objects::Checked,
        replace,
    };
    start(&bytes, machine, &[], how, err)
}

/// Whether the runtime library checks the objects: it fails if one is left alive, and stops when
/// a count changes after its object was freed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Objects {
    Checked,
    Unchecked,
}

/// How an executable runs.
#[derive(Clone, Copy)]
struct How {
    objects: Objects,
    replace: Replace,
}

/// Runs an executable. `asterion` becomes the program if nothing has to happen after it, so a
/// signal reaches the program and no child outlives `asterion` (PRG-05). A machine that does not
/// run programs from memory gets a temporary file instead, and so does a program for another
/// machine, which runs through the program that `ASTERION_RUN_WITH` names, or by itself if the
/// system knows how to run it.
fn start(
    bytes: &[u8],
    machine: Machine,
    arguments: &[String],
    how: How,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let is_here = Machine::here() == Some(machine);
    let in_memory = is_here.then(|| disk::executable_in_memory("asterion-native", bytes));
    if let Some((_file, path)) = in_memory.flatten() {
        let mut command = Command::new(path);
        command.arg0("asterion-native");
        prepare(&mut command, arguments, how);
        if how.replace == Replace::Yes {
            // This comes back only if the system refuses the file.
            let _refused = command.exec();
        } else if let Ok(status) = with_this(&mut command).status() {
            return Ok(code_of(status));
        }
    }
    let file = disk::temporary_executable("asterion-native", bytes)?;
    let mut command = match disk::variable("ASTERION_RUN_WITH").filter(|_| !is_here) {
        Some(program) => {
            let mut command = Command::new(program);
            command.arg(&file);
            command
        }
        None => Command::new(&file),
    };
    prepare(&mut command, arguments, how);
    if is_here {
        with_this(&mut command);
    }
    let status = command.status();
    disk::remove(&file)?;
    let status = match status {
        Err(error) if !is_here => {
            let machine = machine.name();
            writeln!(
                err,
                "error: this machine cannot run a program for {machine}: {error}\n  \
                 `asterion build --target {machine}` writes it to a file for a machine that can"
            )?;
            return Ok(ExitCode::FAILURE);
        }
        status => status?,
    };
    Ok(code_of(status))
}

/// Lets a native program that `asterion` waits for end when `asterion` ends, also by a signal that
/// nothing can catch (PRG-05). The start program asks the system for it.
pub(crate) fn with_this(command: &mut Command) -> &mut Command {
    command.env("ASTERION_PARENT", process::id().to_string())
}

/// Gives the program its arguments and what the runtime library reads from the environment.
fn prepare(command: &mut Command, arguments: &[String], how: How) {
    command.args(arguments);
    if how.objects == Objects::Checked {
        command.env("ASTERION_CHECK_OBJECTS", "2");
        command.envs(text::color_variable().map(|name| (name, "1")));
    }
}

/// The exit code of a program that ended. There is none if a signal ended it.
fn code_of(status: ExitStatus) -> ExitCode {
    let code = status.code().map(u8::try_from);
    code.and_then(Result::ok)
        .map_or(ExitCode::FAILURE, ExitCode::from)
}

/// What an executable is wanted for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wanted {
    Build,
    Run,
    Test,
}

/// An executable, and the name of its file.
struct Executable {
    bytes: Vec<u8>,
    name: String,
}

/// The executable of a program, or `None` after the problems were shown.
fn executable(
    path: &Path,
    machine: Machine,
    library: &Library,
    wanted: Wanted,
    err: &mut impl Write,
) -> io::Result<Option<Executable>> {
    let compiled = match wanted {
        Wanted::Build | Wanted::Run => {
            program::compile(path, Some(PackageTarget::Native), library, err)?
        }
        Wanted::Test => program::compile_tests(path, PackageTarget::Native, library, err)?,
    };
    let Some(mut compiled) = compiled else {
        return Ok(None);
    };
    // The accepted APIs are compared by a build and by the tests (PRG-27).
    if wanted != Wanted::Run && compiled.compilation.program.is_some() {
        api::warn(path, &compiled.compilation.apis, err)?;
    }
    let Some(mut program) = compiled.compilation.program.take() else {
        return Ok(None);
    };
    // The tests of modules for the browser run there only (PKG-03).
    program.tests.retain(|test| {
        let is_for_browser = compiled.targets.is_browser_module(&test.module);
        wanted != Wanted::Test || !is_for_browser
    });
    let name = compiled.places.first().and_then(|place| place.name.clone());
    let program = match wanted {
        Wanted::Test => program.for_tests(),
        Wanted::Build | Wanted::Run if program.main.is_none() => {
            program::no_main(path, err)?;
            return Ok(None);
        }
        Wanted::Build | Wanted::Run => program.for_main(),
    };
    let standard = standard_files(&program, library);
    let Some(image) = image(&program, machine, &standard, err)? else {
        return Ok(None);
    };
    let Some(start) = runtime(starts::needed(&program, library), machine, err)? else {
        return Ok(None);
    };
    let bytes = asterion_codegen_native::executable(&start, &image, machine);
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
    machine: Machine,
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
        match asterion_codegen_native::clif(&mir, machine) {
            Ok(text) => writeln!(err, "{text}")?,
            Err(problem) => writeln!(err, "error: the compiler made a mistake: {problem}")?,
        }
    }
    match asterion_codegen_native::compile(&mir, machine) {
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

/// Where the start program for a machine is: the file that `ASTERION_RUNTIME` names, or the one
/// next to `asterion` that the program needs.
fn runtime_path(start: Start, machine: Machine) -> io::Result<PathBuf> {
    match disk::variable("ASTERION_RUNTIME") {
        Some(path) => Ok(PathBuf::from(path)),
        None => disk::next_to_self(&start.file(machine)),
    }
}

/// The start program of the runtime library for a machine. `None` after the problem was shown.
fn runtime(start: Start, machine: Machine, err: &mut impl Write) -> io::Result<Option<Vec<u8>>> {
    let path = runtime_path(start, machine)?;
    match disk::read(&path) {
        Ok(bytes) if Machine::of_executable(&bytes) == Some(machine) => Ok(Some(bytes)),
        Ok(_) => {
            writeln!(
                err,
                "error: the runtime library at {} is not for {}",
                path.display(),
                machine.name()
            )?;
            Ok(None)
        }
        Err(error) if Machine::here() != Some(machine) => {
            let name = machine.name();
            writeln!(
                err,
                "error: the runtime library for {name} is not installed: cannot read {}: {error}\n  \
                 `just runtime-for {name}` builds it",
                path.display()
            )?;
            Ok(None)
        }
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
