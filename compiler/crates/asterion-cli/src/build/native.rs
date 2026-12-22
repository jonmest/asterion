//! `asterion build`, `run`, and `test` for a machine: a static executable for Linux on
//! x86-64 or arm64, made from the start program of the runtime library and the compiled program
//! (`design/decisions/0029-the-native-spine.md`).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use asterion_codegen_native::{Machine, StartMark};
use asterion_compile::{Library, Program};
use asterion_mir_counts::Slip;
use asterion_mir_verify::Stage;
use asterion_span::{FileId, UnorderedSet};

use crate::disk;
use crate::program::{self, Compiled};
use crate::text;

use super::dist::{self, Kind};
use super::record::{Build, File};
use super::starts::{self, Start};

/// What the build of an executable is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// It runs `main`.
    Main,
    /// It runs the tests.
    Tests,
}

/// Whether the runtime library for a machine is there, which `asterion build` puts into each
/// executable.
pub(crate) fn is_available(machine: Machine) -> bool {
    [Start::Plain, Start::Full]
        .into_iter()
        .all(|start| runtime_path(start, machine).is_ok_and(|path| disk::is_file(&path)))
}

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
    let Some(prepared) = prepare(path, library, Purpose::Main, err)? else {
        return Ok(None);
    };
    let Some(Executable { bytes, start }) = prepared.executable(machine, err)? else {
        return Ok(None);
    };
    let Some(locked) = dist::locked(path, err)? else {
        return Ok(None);
    };
    let made = [File {
        name: prepared.name,
        content: bytes,
    }];
    let build = Build {
        compiled: &prepared.compiled,
        target: machine.name(),
        added: &[&start],
        locked: &locked,
        foreign: &[],
        read: &[],
        image: None,
        made: &made,
    };
    let to = folder_of(path).join("dist");
    dist::write(&to, &build, Kind::Executables)?;
    let [File { name, .. }] = made;
    let to = to.join(name);
    writeln!(err, "wrote {}", to.display())?;
    Ok(Some(to))
}

/// The folder that `dist` is in, for the program at `path`, which can be a single file.
pub(super) fn folder_of(path: &Path) -> &Path {
    if disk::is_folder(path) {
        path
    } else {
        path.parent().unwrap_or(Path::new(""))
    }
}

/// Runs the program at `path` with `arguments`, and ends with its exit code (PRG-05).
pub(crate) fn run(
    path: &Path,
    machine: Machine,
    arguments: &[String],
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let library = Library::new();
    let Some(prepared) = prepare(path, &library, Purpose::Main, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(Executable { bytes, .. }) = prepared.executable(machine, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    start(&bytes, machine, arguments, Objects::Unchecked, err)
}

/// Runs the tests of the program at `path`. The runtime library counts the objects, and a test
/// that leaves one alive fails. It also marks each object and keeps freed ones, so that a count
/// that is one too low stops the test (`ASTERION_CHECK_OBJECTS=2`).
pub(crate) fn test(
    path: &Path,
    machine: Machine,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(prepared) = prepare(path, library, Purpose::Tests, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(Executable { bytes, .. }) = prepared.executable(machine, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    start(&bytes, machine, &[], Objects::Checked, err)
}

/// Whether the runtime library checks the objects: it fails if one is left alive, and stops when
/// a count changes after its object was freed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Objects {
    Checked,
    Unchecked,
}

/// Runs an executable from a temporary file, and removes the file when it ends. One for another
/// machine runs through the program that `ASTERION_RUN_WITH` names, or by itself if the system
/// knows how to run it.
fn start(
    bytes: &[u8],
    machine: Machine,
    arguments: &[String],
    objects: Objects,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let file = disk::temporary_executable("asterion-native", bytes)?;
    let is_here = Machine::here() == Some(machine);
    let mut command = match disk::variable("ASTERION_RUN_WITH").filter(|_| !is_here) {
        Some(program) => {
            let mut command = Command::new(program);
            command.arg(&file);
            command
        }
        None => Command::new(&file),
    };
    command.args(arguments);
    if objects == Objects::Checked {
        command.env("ASTERION_CHECK_OBJECTS", "2");
        command.envs(text::color_variable().map(|name| (name, "1")));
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
    let code = status.code().map(u8::try_from);
    Ok(code
        .and_then(Result::ok)
        .map_or(ExitCode::FAILURE, ExitCode::from))
}

/// A program that is ready to become an executable for any machine.
pub(super) struct Prepared {
    pub(super) compiled: Compiled,
    program: Program,
    /// The files that belong to the standard library.
    standard: UnorderedSet<FileId>,
    /// The name of the file of its executable.
    pub(super) name: String,
    /// The start program that it needs.
    start: Start,
}

/// An executable.
pub(super) struct Executable {
    pub(super) bytes: Vec<u8>,
    /// The start program that it begins with.
    pub(super) start: Vec<u8>,
}

/// Compiles the program at `path` up to where the machine matters, or `None` after the problems
/// were shown.
fn prepare(
    path: &Path,
    library: &Library,
    purpose: Purpose,
    err: &mut impl Write,
) -> io::Result<Option<Prepared>> {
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
    Ok(Some(Prepared {
        standard: standard_files(&program, library),
        name: name.unwrap_or_else(|| "main".to_owned()),
        start: starts::needed(&program, library),
        compiled,
        program,
    }))
}

/// Compiles the program at `path` up to where the machine matters, or `None` after the problems
/// were shown.
pub(super) fn prepared(
    path: &Path,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<Option<Prepared>> {
    prepare(path, library, Purpose::Main, err)
}

impl Prepared {
    /// Whether the program can open connections with TLS, for which it needs root certificates.
    pub(super) fn has_tls(&self) -> bool {
        self.start > Start::Plain
    }

    /// The machines whose start program is installed, or this one if none is, so that building for
    /// it says what is missing.
    pub(super) fn machines(&self) -> Vec<Machine> {
        let is_installed = |machine: &Machine| {
            let path = runtime_path(self.start, *machine);
            let start = path.and_then(|path| disk::read(&path));
            start.is_ok_and(|start| Machine::of_executable(&start) == Some(*machine))
        };
        let machines: Vec<_> = Machine::ALL.into_iter().filter(is_installed).collect();
        if machines.is_empty() {
            vec![Machine::here().unwrap_or(Machine::X64)]
        } else {
            machines
        }
    }

    /// The executable for a machine, or `None` after the problems were shown.
    pub(super) fn executable(
        &self,
        machine: Machine,
        err: &mut impl Write,
    ) -> io::Result<Option<Executable>> {
        let Some(image) = image(&self.program, machine, &self.standard, err)? else {
            return Ok(None);
        };
        let Some(start) = runtime(self.start, machine, err)? else {
            return Ok(None);
        };
        let bytes = asterion_codegen_native::executable(&start, &image, machine);
        Ok(Some(Executable { bytes, start }))
    }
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
    let shown = path.display();
    let name = machine.name();
    let is_here = Machine::here() == Some(machine);
    let command = if is_here {
        "just runtime".to_owned()
    } else {
        format!("just runtime-for {name}")
    };
    match disk::read(&path) {
        Ok(bytes) if Machine::of_executable(&bytes) != Some(machine) => {
            writeln!(
                err,
                "error: the runtime library at {shown} is not for {name}"
            )?;
        }
        Ok(bytes) if !StartMark::is_in(&bytes) => {
            writeln!(
                err,
                "error: the runtime library at {shown} was built for another version of \
                 `asterion`\n  `{command}` builds the one that fits"
            )?;
        }
        Ok(bytes) => return Ok(Some(bytes)),
        Err(error) if is_here => {
            writeln!(
                err,
                "error: cannot read the runtime library of the native target at {shown}: \
                 {error}\n  `{command}` builds it"
            )?;
        }
        Err(error) => {
            writeln!(
                err,
                "error: the runtime library for {name} is not installed: cannot read {shown}: \
                 {error}\n  `{command}` builds it"
            )?;
        }
    }
    Ok(None)
}
