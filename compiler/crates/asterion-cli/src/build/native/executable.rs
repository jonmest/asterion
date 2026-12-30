//! `asterion build`, `run`, and `test` for a machine: a static executable for Linux on
//! x86-64 or arm64, made from the start program of the runtime library and the compiled program
//! (`design/decisions/0029-the-native-spine.md`).

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_codegen_native::{Machine, StartMark};
use asterion_compile::{PackageTarget, Program};
use asterion_mir_lower::Paths;
use asterion_span::{FileId, UnorderedSet};

use crate::build::Aim;
use crate::build::dist;
use crate::build::record::{Build, File};
use crate::changes::{api, proto};
use crate::disk::{self, Use};
use crate::program::{self, Code, Compiled, Session};
use crate::run::Replace;
use crate::test::{self, Chosen};
use crate::text;
use crate::tools::coverage::Coverage;

use super::launch::{self, How, Objects};
use super::mir;
use super::starts::{self, Start};

/// Writes the executable of the program at `path` into `dist`, named after the package.
pub(crate) fn build(
    path: &Path,
    machine: Machine,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let made = built(path, machine, library, err)?;
    Ok(made.map_or(ExitCode::FAILURE, |_| ExitCode::SUCCESS))
}

/// Writes the executable as `build` does, and gives its path. `None` after its problems were shown.
pub(crate) fn built(
    path: &Path,
    machine: Machine,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<Option<PathBuf>> {
    let Some(prepared) = prepare(path, library, Wanted::Build, err)? else {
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
    dist::write(&to, &build, Use::Running)?;
    let [File { name, .. }] = made;
    let to = to.join(name);
    writeln!(err, "wrote {}", to.display())?;
    writeln!(err, "{}", text::uses(&prepared.compiled.compilation))?;
    Ok(Some(to))
}

/// The folder that `dist` is in, for the program at `path`, which can be a single file.
pub(crate) fn folder_of(path: &Path) -> &Path {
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
    let Some(File { content, .. }) = to_run(path, machine, &Session::new(), err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let how = How {
        objects: Objects::Unchecked,
        variables: &[],
        replace: Replace::Yes,
    };
    launch::start(&content, machine, arguments, how, err)
}

/// The executable of the program at `path` as `asterion run` and `asterion dev` start it, with the
/// name of the package. `None` after its problems were shown.
pub(crate) fn to_run(
    path: &Path,
    machine: Machine,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<Option<File>> {
    let Some(prepared) = prepare(path, library, Wanted::Run, err)? else {
        return Ok(None);
    };
    let executable = prepared.executable(machine, err)?;
    Ok(executable.map(|executable| File {
        name: prepared.name,
        content: executable.bytes,
    }))
}

/// Runs the chosen tests of the program at `path`. The runtime library counts the objects, and a test
/// that leaves one alive fails. It also marks each object and keeps freed ones, so that a count
/// that is one too low stops the test (`ASTERION_CHECK_OBJECTS=2`). `None` if no test is one that was
/// asked for.
pub(crate) fn test(
    path: &Path,
    machine: Machine,
    library: &Session,
    chosen: Chosen<'_>,
    err: &mut impl Write,
) -> io::Result<Option<ExitCode>> {
    let Some(prepared) = prepare(path, library, Wanted::Test(chosen), err)? else {
        return Ok(Some(ExitCode::FAILURE));
    };
    if !prepared.has_tests {
        return Ok(None);
    }
    if test::is_done(&prepared.program) {
        return Ok(Some(ExitCode::SUCCESS));
    }
    let Some(Executable { bytes, .. }) = prepared.executable(machine, err)? else {
        return Ok(Some(ExitCode::FAILURE));
    };
    let points = &prepared.program.points;
    let coverage = chosen
        .has_coverage
        .then(|| Coverage::new(points, &prepared.compiled.compilation));
    let coverage = coverage.flatten();
    let mut variables = chosen.variables();
    variables.extend(coverage.as_ref().map(Coverage::variable));
    let how = How {
        objects: Objects::Checked,
        variables: &variables,
        replace: chosen.replace,
    };
    let code = launch::start(&bytes, machine, &[], how, err)?;
    if let Some(coverage) = coverage {
        coverage.show(folder_of(path), &mut text::output(), err)?;
    }
    Ok(Some(code))
}

/// The executable of the program at `path` for a debugger on this machine (PRG-76), or `None` after
/// the problems were shown. With `test`, it runs the first test with this text in its module and
/// name.
pub(crate) fn for_debugger(
    path: &Path,
    machine: Machine,
    test: Option<&str>,
    err: &mut impl Write,
) -> io::Result<Option<Vec<u8>>> {
    let wanted = test.map_or(Wanted::Run, |text| Wanted::Test(Chosen::only(text)));
    let library = Session::new();
    let Some(mut prepared) = prepare_as(path, &library, wanted, Code::Named, err)? else {
        return Ok(None);
    };
    if let Some(text) = test.filter(|_| !prepared.has_tests) {
        Chosen::only(text).say_none(err)?;
        return Ok(None);
    }
    prepared.program.tests.truncate(1);
    prepared.for_debugger(machine, err)
}

/// What an executable is wanted for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wanted<'arguments> {
    Build,
    Run,
    Test(Chosen<'arguments>),
}

/// A program that is ready to become an executable for any machine.
pub(crate) struct Prepared {
    pub(crate) compiled: Compiled,
    program: Program,
    /// Whether it has a test that was asked for, which may not have to run again.
    has_tests: bool,
    /// The files that belong to the standard library.
    standard: UnorderedSet<FileId>,
    /// The name of the file of its executable.
    pub(crate) name: String,
    /// The start program that it needs.
    start: Start,
}

/// An executable.
pub(crate) struct Executable {
    pub(crate) bytes: Vec<u8>,
    /// The start program that it begins with.
    pub(crate) start: Vec<u8>,
}

/// Compiles the program at `path` up to where the machine matters, or `None` after the problems
/// were shown.
fn prepare(
    path: &Path,
    library: &Session,
    wanted: Wanted<'_>,
    err: &mut impl Write,
) -> io::Result<Option<Prepared>> {
    let has_coverage = matches!(wanted, Wanted::Test(chosen) if chosen.has_coverage);
    let code = if has_coverage {
        Code::Covered
    } else {
        Code::Plain
    };
    prepare_as(path, library, wanted, code, err)
}

fn prepare_as(
    path: &Path,
    library: &Session,
    wanted: Wanted<'_>,
    code: Code,
    err: &mut impl Write,
) -> io::Result<Option<Prepared>> {
    let compiled = match wanted {
        Wanted::Build => program::compile(path, Some(PackageTarget::Native), library, err)?,
        Wanted::Run => program::compile_to_run(path, PackageTarget::Native, code, library, err)?,
        Wanted::Test(_) => program::compile_tests(path, PackageTarget::Native, code, library, err)?,
    };
    let Some(mut compiled) = compiled else {
        return Ok(None);
    };
    if wanted == Wanted::Build
        && text::refuses_unfinished(&compiled.compilation, Aim::Finished, err)?
    {
        return Ok(None);
    }
    // The accepted APIs are compared by a build and by the tests (PRG-27).
    if wanted != Wanted::Run && compiled.compilation.program.is_some() {
        api::warn(path, &compiled.compilation.apis, err)?;
        proto::warn(path, err)?;
    }
    let Some(mut program) = compiled.compilation.program.take() else {
        return Ok(None);
    };
    // The tests of modules for the browser run there only (PKG-03).
    program.tests.retain(|test| {
        let is_for_browser = compiled.targets.is_browser_module(&test.module);
        !matches!(wanted, Wanted::Test(_)) || !is_for_browser
    });
    let name = compiled.places.first().and_then(|place| place.name.clone());
    let has_tests = match wanted {
        Wanted::Test(chosen) => chosen.has_any(&program),
        Wanted::Build | Wanted::Run => false,
    };
    let program = match wanted {
        Wanted::Test(chosen) => chosen.tests_of(program, 0, err)?,
        Wanted::Build | Wanted::Run if program.main.is_none() => {
            text::no_main(path, err)?;
            return Ok(None);
        }
        Wanted::Build | Wanted::Run => program.for_main(),
    };
    Ok(Some(Prepared {
        standard: standard_files(&program, library),
        name: name.unwrap_or_else(|| "main".to_owned()),
        start: starts::needed(&program, library),
        compiled,
        program,
        has_tests,
    }))
}

/// Compiles the program at `path` up to where the machine matters, or `None` after the problems
/// were shown.
pub(crate) fn prepared(
    path: &Path,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<Option<Prepared>> {
    prepare(path, library, Wanted::Build, err)
}

impl Prepared {
    /// Whether the program can open connections with TLS, for which it needs root certificates.
    pub(crate) fn has_tls(&self) -> bool {
        self.start.has_tls()
    }

    /// The machines whose start program is installed, or this one if none is, so that building for
    /// it says what is missing.
    pub(crate) fn machines(&self) -> Vec<Machine> {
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
    pub(crate) fn executable(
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
        let bytes = if is_for_debugger() {
            self.for_debugger(machine, err)?.unwrap_or_default()
        } else {
            asterion_codegen_native::executable(&start, &image, machine)
        };
        Ok(Some(Executable { bytes, start }))
    }

    /// The executable for a debugger (PRG-76), or `None` after the problems were shown.
    /// Its files have paths from the folder of the package.
    fn for_debugger(&self, machine: Machine, err: &mut impl Write) -> io::Result<Option<Vec<u8>>> {
        let files = &self.compiled.compilation.files;
        let folder = self.compiled.places.first().map(|place| &*place.folder);
        let folder = disk::full_path(folder.unwrap_or(Path::new(".")))?;
        let path_of = |file: FileId| {
            let path = PathBuf::from(files[file].path());
            let path = disk::full_path(&path).unwrap_or(path);
            let path = path.strip_prefix(&folder).unwrap_or(&path);
            Some(path.to_string_lossy().into_owned())
        };
        let paths = Paths {
            folder: &folder.to_string_lossy(),
            of: &path_of,
        };
        let mir = mir::for_debugger(&self.program, &self.standard, paths, err)?;
        let start = runtime(self.start, machine, err)?;
        let Some((mir, start)) = mir.zip(start) else {
            return Ok(None);
        };
        match asterion_codegen_native::executable_for_debugger(&mir, &start, machine, disk::cores())
        {
            Ok(bytes) => Ok(Some(bytes)),
            Err(problem) => {
                writeln!(err, "error: the compiler made a mistake: {problem}")?;
                Ok(None)
            }
        }
    }
}

/// The files of the program that belong to the standard library.
fn standard_files(program: &Program, library: &Session) -> UnorderedSet<FileId> {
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
    let program = program.clone().with_closures_in_place();
    if disk::variable("ASTERION_DEBUG_CORE").is_some() {
        writeln!(err, "{program}")?;
    }
    let Some(mir) = mir::of(&program, standard, err)? else {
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
    match asterion_codegen_native::compile(&mir, machine, disk::cores()) {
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

/// Whether every program is built as for a debugger, with `ASTERION_FOR_DEBUGGER`, so that the tests
/// can show that such a program does the same. Only a debug build of `asterion` reads it.
fn is_for_debugger() -> bool {
    cfg!(debug_assertions) && disk::variable("ASTERION_FOR_DEBUGGER").is_some()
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
    match disk::read(&path) {
        Ok(bytes) if Machine::of_executable(&bytes) != Some(machine) => writeln!(
            err,
            "error: the runtime library at {shown} is not for {}",
            machine.name()
        )?,
        Ok(bytes) if !StartMark::is_in(&bytes) => writeln!(
            err,
            "error: the runtime library at {shown} was built for another version of `asterion`\n  {}",
            starts::source(&starts::recipe(start, machine))
        )?,
        Ok(bytes) => return Ok(Some(bytes)),
        Err(error) => {
            let reason = format!("{shown}: {error}");
            writeln!(err, "error: {}", starts::missing(start, machine, &reason))?;
        }
    }
    Ok(None)
}
