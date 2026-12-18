//! Compiles the program in a folder, and runs it.

use std::fmt::Write as _;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use asterion_compile::{Compilation, Package, Source};
use asterion_render::Sources;

use crate::packages::lock::{self, Mode};
use crate::packages::search::Found;
use crate::packages::version::Version;
use crate::{audit, disk, packages, text};

/// A program after compiling.
pub(crate) struct Compiled {
    /// What the compiler made of it. There is no program if it has errors.
    pub(crate) compilation: Compilation,
    /// Its packages, in the order that the compiler got them in.
    pub(crate) places: Vec<Place>,
    /// The version that its `asterion.toml` gives it.
    pub(crate) version: Option<Version>,
}

/// Where a package is.
pub(crate) struct Place {
    pub(crate) name: Option<String>,
    /// The folder with its files of foreign code.
    pub(crate) foreign: PathBuf,
}

/// Compiles the program at `path`, and shows its problems. `None` if its files cannot be read.
pub(crate) fn compile(path: &Path, err: &mut impl Write) -> io::Result<Option<Compiled>> {
    compile_as(path, Mode::Keep, err)
}

/// Compiles the program at `path` together with its test files (MOD-03).
pub(crate) fn compile_tests(path: &Path, err: &mut impl Write) -> io::Result<Option<Compiled>> {
    compile_files(path, Mode::Keep, Files::WithTests, err)
}

/// Which files of a package are read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Files {
    /// Those of a normal build.
    Program,
    /// Also its test files.
    WithTests,
}

/// Whether the module with this path is a test file (MOD-03).
fn is_test_file(module: &str) -> bool {
    let name = module.rsplit_once('/').map_or(module, |(_, name)| name);
    module.starts_with("tests/") || name.ends_with("_test")
}

/// Compiles the program at `path`. With `Mode::Leave`, its `asterion.lock` and its list of trusted
/// packages are not looked at, which is for a package that is only compared and never runs.
pub(crate) fn compile_as(
    path: &Path,
    mode: Mode,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    compile_files(path, mode, Files::Program, err)
}

fn compile_files(
    path: &Path,
    mode: Mode,
    files: Files,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let Some(found) = find(path, mode, err)? else {
        return Ok(None);
    };
    let version = found.first().and_then(|package| package.version.clone());
    let mut packages = Vec::new();
    let mut places = Vec::new();
    let trusted = found.first().map(|package| package.trusted.clone());
    for package in found {
        // Only the test files of the program itself are read.
        let files = if packages.is_empty() {
            files
        } else {
            Files::Program
        };
        let Some(sources) = sources(&package.folder, files, err)? else {
            return Ok(None);
        };
        places.push(Place {
            name: package.name.clone(),
            foreign: folder(&package.folder),
        });
        packages.push(Package {
            name: package.name,
            line: package.version.as_ref().map(Version::line),
            dependencies: package.dependencies,
            layers: package.layers,
            sources,
        });
    }
    let is_empty = |package: &Package| package.sources.is_empty();
    if packages.first().is_none_or(is_empty) {
        let root = root(path);
        writeln!(err, "{}: there are no `.ast` files here", root.display())?;
        return Ok(None);
    }
    let compilation = asterion_compile::compile_packages(packages);
    let sources = Sources {
        files: &compilation.files,
        find_node: &|node| compilation.find(node),
    };
    text::show_all(compilation.diagnostics.iter(), &sources, err)?;
    let problems = match mode {
        Mode::Keep | Mode::Renew => {
            audit::problems(&compilation.audit, &trusted.unwrap_or_default())
        }
        Mode::Leave => Vec::new(),
    };
    if compilation.program.is_some() && !problems.is_empty() {
        let file = path.join(packages::manifest::FILE);
        for problem in problems {
            writeln!(err, "{}: {problem}", file.display())?;
        }
        return Ok(None);
    }
    Ok(Some(Compiled {
        compilation,
        places,
        version,
    }))
}

/// Finds the packages of the program at `path`, and compares those from Git with `asterion.lock`
/// (PKG-08). `None` if something is wrong with them, which is then reported.
pub(crate) fn find(
    path: &Path,
    mode: Mode,
    err: &mut impl Write,
) -> io::Result<Option<Vec<Found>>> {
    let packages = match packages::search::find(path) {
        Ok(packages) => packages,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(None);
        }
    };
    if let Err(error) = lock::check(path, &packages.fetched, mode) {
        writeln!(err, "{error}")?;
        return Ok(None);
    }
    Ok(Some(packages.found))
}

/// Reads the source files of the package at `path`. `None` if one of them cannot be read.
fn sources(path: &Path, files: Files, err: &mut impl Write) -> io::Result<Option<Vec<Source>>> {
    let root = root(path);
    // The modules in `tests/` next to `src/` have paths that start with `tests/`.
    let tests = path.join("tests");
    let has_tests = files == Files::WithTests && root != path && disk::is_folder(&tests);
    let folders = [(root.clone(), root), (tests, path.to_owned())];
    let count = if has_tests { 2 } else { 1 };
    let mut sources = Vec::new();
    for (folder, root) in folders.iter().take(count) {
        let found = match disk::source_files(folder) {
            Ok(found) => found,
            Err(error) => {
                writeln!(err, "{}: {error}", folder.display())?;
                return Ok(None);
            }
        };
        for file in &found {
            let module = module(file, root);
            // A single file is the program, whatever it is called.
            let is_left_out =
                files == Files::Program && disk::is_folder(folder) && is_test_file(&module);
            if is_left_out {
                continue;
            }
            let Some(text) = text::read(file, err)? else {
                return Ok(None);
            };
            sources.push(Source {
                path: file.to_string_lossy().into_owned(),
                module,
                text,
            });
        }
    }
    Ok(Some(sources))
}

/// The folder that the paths of modules start from (MOD-01), or a single file.
fn root(path: &Path) -> PathBuf {
    let src = path.join("src");
    if src.is_dir() { src } else { path.to_owned() }
}

/// The folder of the package at `path` that contains its files of foreign code.
fn folder(path: &Path) -> PathBuf {
    let root = root(path);
    if root.is_dir() {
        return root;
    }
    let parent = root
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    parent.unwrap_or(Path::new(".")).to_owned()
}

/// The addresses of the folders with the files of foreign code, one for each package, so that Node
/// finds them.
pub(crate) fn addresses(places: &[Place]) -> io::Result<Vec<String>> {
    places.iter().map(|place| address(&place.foreign)).collect()
}

fn address(folder: &Path) -> io::Result<String> {
    let folder = disk::full_path(folder)?;
    let mut address = "file://".to_owned();
    for byte in folder.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            address.push(char::from(*byte));
        } else {
            write!(address, "%{byte:02X}").ok();
        }
    }
    address.push('/');
    Ok(address)
}

/// The path of the module in `file`, such as `domain/order`.
fn module(file: &Path, root: &Path) -> String {
    let inside = file.strip_prefix(root).unwrap_or(file);
    let path = if inside.as_os_str().is_empty() {
        Path::new(file.file_name().unwrap_or_default())
    } else {
        inside
    };
    let path = path.with_extension("");
    let parts = path.iter().map(|part| part.to_string_lossy());
    parts.collect::<Vec<_>>().join("/")
}

/// A function of foreign code that a program uses.
#[derive(Clone, Copy)]
pub(crate) struct Wanted<'program> {
    pub(crate) name: &'program str,
    /// The file that it should be in, from the folder of its package.
    pub(crate) file: &'program str,
    /// The place of its package in the list of packages.
    pub(crate) package: usize,
}

impl Wanted<'_> {
    /// The file of the function.
    pub(crate) fn path(&self, places: &[Place]) -> PathBuf {
        let place = places.get(self.package).or(places.first());
        let folder = place.map_or(Path::new("."), |place| &place.foreign);
        folder.join(self.file)
    }
}

/// Whether the files of foreign code are there. Reports the first one that is not.
pub(crate) fn has_foreign_files<'program>(
    functions: impl Iterator<Item = Wanted<'program>>,
    places: &[Place],
    err: &mut impl Write,
) -> io::Result<bool> {
    for function in functions {
        let file = function.path(places);
        if let Err(error) = disk::read(&file) {
            let (file, name) = (file.display(), function.name);
            writeln!(
                err,
                "{file}: {error}. The function `{name}` should be in it"
            )?;
            return Ok(false);
        }
    }
    Ok(true)
}

/// Runs JavaScript, which gets `arguments` and the standard input. The exit code is that of Node.
pub(crate) fn run_with_node(
    code: &str,
    arguments: &[String],
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    // The code is in a file, so that the standard input is free for the program (PRG-11).
    let file = disk::temporary("asterion", code.as_bytes())?;
    let mut command = Command::new("node");
    // Foreign code is always a module. Node would guess that, and warn about it, if a
    // folder above has a `package.json` that does not say so.
    command.arg("--disable-warning=MODULE_TYPELESS_PACKAGE_JSON");
    command.arg(&file).args(arguments);
    let status = command.status();
    disk::remove(&file)?;
    let status = match status {
        Ok(status) => status,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            writeln!(
                err,
                "programs run with Node, which is not installed: https://nodejs.org"
            )?;
            return Ok(ExitCode::FAILURE);
        }
        Err(error) => return Err(error),
    };
    // There is no code if a signal ended Node.
    let code = status.code().map(u8::try_from);
    Ok(code
        .and_then(Result::ok)
        .map_or(ExitCode::FAILURE, ExitCode::from))
}

/// Reports that a program cannot start, because it is a library (PRG-01).
pub(crate) fn no_main(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let path = path.display();
    writeln!(
        err,
        "{path}: a program needs a function `main` in `main.ast`"
    )?;
    Ok(ExitCode::FAILURE)
}
