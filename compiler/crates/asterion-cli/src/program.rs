//! Compiles the program in a folder, and runs it.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_compile::{Compilation, Library, Origin, Package, Source, Used};
use asterion_render::Sources;

use crate::build::record;
use crate::packages::lock::{self, Mode};
use crate::packages::offers;
use crate::packages::search::Found;
use crate::packages::update;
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
    /// The packages that its `asterion.toml` trusts (PKG-11).
    pub(crate) trusted: Vec<String>,
    /// The packages that only its tests can reach (PKG-18).
    pub(crate) only_for_tests: Vec<String>,
    /// What it reaches of the foreign code of its dependencies (PKG-11).
    pub(crate) reached: audit::Reached,
    /// The hash of the source files that were read (PKG-19).
    pub(crate) read: String,
}

/// Where a package is.
pub(crate) struct Place {
    pub(crate) name: Option<String>,
    /// Its folder, or the one around a single file.
    pub(crate) folder: PathBuf,
    /// The folder with its files of foreign code.
    pub(crate) foreign: PathBuf,
    pub(crate) version: Option<Version>,
}

impl Place {
    fn of(package: &Found) -> Self {
        Self {
            name: package.name.clone(),
            folder: around(&package.folder),
            foreign: folder(&package.folder),
            version: package.version.clone(),
        }
    }
}

/// Compiles the program at `path` with `library`, and shows its problems. `None` if its files
/// cannot be read.
pub(crate) fn compile(
    path: &Path,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    compile_as(path, Mode::Keep, library, err)
}

/// Compiles the program at `path` together with its test files (MOD-03).
pub(crate) fn compile_tests(
    path: &Path,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let request = Request {
        mode: Mode::Keep,
        files: Files::WithTests,
        trust: Trust::Checked,
        library,
    };
    compile_files(&Target::Program(path), &request, err)
}

/// Where the package to compile is.
pub(crate) enum Target<'disk> {
    /// A program or package in this folder of the user.
    Program(&'disk Path),
    /// A package from Git in `folder`, which is inside `checkout`, with the lock folder `lock`.
    Fetched {
        folder: &'disk Path,
        checkout: &'disk Path,
        lock: &'disk Path,
    },
}

impl Target<'_> {
    /// The folder that holds the files of the package.
    fn folder(&self) -> &Path {
        match self {
            Self::Program(path) => path,
            Self::Fetched { folder, .. } => folder,
        }
    }
}

/// Which files of a package are read.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Files {
    /// Those of a normal build.
    Program,
    /// Also its test files.
    WithTests,
}

/// How a package is compiled.
#[derive(Clone, Copy)]
pub(crate) struct Request<'library> {
    pub(crate) mode: Mode,
    pub(crate) files: Files,
    pub(crate) trust: Trust,
    /// The standard library, which the compilations of one process share.
    pub(crate) library: &'library Library,
}

/// Whether the list of trusted packages is checked (PKG-11).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Trust {
    /// Report the packages that are missing from `[trust]`.
    Checked,
    /// Leave the check to the caller.
    Skipped,
}

/// Whether the last part of a module path ends in `_test` (MOD-03).
fn has_test_name(module: &str) -> bool {
    let name = module.rsplit_once('/').map_or(module, |(_, name)| name);
    name.ends_with("_test")
}

/// Compiles the program at `path`. With `Mode::Leave`, its `asterion.lock` and its list of trusted
/// packages are not looked at, which is for a package that is only compared and never runs.
pub(crate) fn compile_as(
    path: &Path,
    mode: Mode,
    library: &Library,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let request = Request {
        mode,
        files: Files::Program,
        trust: Trust::Checked,
        library,
    };
    compile_files(&Target::Program(path), &request, err)
}

/// Compiles the package from Git in `folder`, which is inside `checkout`, with the lock file of
/// the program in `lock`. With `Mode::Leave`, its list of trusted packages is not looked at.
pub(crate) fn compile_fetched(
    folder: &Path,
    checkout: &Path,
    lock: &Path,
    mode: Mode,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let target = Target::Fetched {
        folder,
        checkout,
        lock,
    };
    let request = Request {
        mode,
        files: Files::Program,
        trust: Trust::Checked,
        library: &Library::new(),
    };
    compile_files(&target, &request, err)
}

/// Which files of the next package are read. Only the test files of the program itself are read,
/// and it comes first.
fn files_of(wanted: Files, before: &[Package]) -> Files {
    if before.is_empty() {
        wanted
    } else {
        Files::Program
    }
}

pub(crate) fn compile_files(
    target: &Target<'_>,
    request: &Request<'_>,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let Some(found) = find(target, request.mode, err)? else {
        return Ok(None);
    };
    let mut packages = Vec::new();
    let mut places = Vec::new();
    let trusted = found
        .first()
        .map_or_else(Vec::new, |first| first.trusted.clone());
    let only_for_tests = only_for_tests(&found);
    for (offers, package) in offers::all(&found).into_iter().zip(found) {
        let files = files_of(request.files, &packages);
        let Some(sources) = sources(&package.folder, files, err)? else {
            return Ok(None);
        };
        places.push(Place::of(&package));
        packages.push(Package {
            name: package.name,
            line: package.version.as_ref().map(Version::line),
            dependencies: package.dependencies,
            layers: package.layers,
            offers,
            sources,
        });
    }
    let is_empty = |package: &Package| package.sources.is_empty();
    if packages.first().is_none_or(is_empty) {
        let root = root(target.folder());
        writeln!(err, "{}: there are no `.ast` files here", root.display())?;
        return Ok(None);
    }
    let read = record::sources(&packages);
    let compilation = asterion_compile::compile_packages(request.library, packages);
    let sources = Sources {
        files: &compilation.files,
        find_node: &|node| compilation.find(node),
    };
    text::show_all(compilation.diagnostics.iter(), &sources, err)?;
    let compiled = Compiled {
        reached: audit::reached(&compilation, &places, request.files),
        version: places.first().and_then(|place| place.version.clone()),
        compilation,
        places,
        trusted,
        only_for_tests,
        read,
    };
    let problems = if request.mode == Mode::Leave || request.trust == Trust::Skipped {
        Vec::new()
    } else {
        audit::problems(&compiled, request.files)
    };
    if compiled.compilation.program.is_some() && !problems.is_empty() {
        reject_problems(target.folder(), problems, err)?;
        return Ok(None);
    }
    Ok(Some(compiled))
}

/// Writes the problems about `[trust]` as errors of the manifest at `path`.
fn reject_problems(path: &Path, problems: Vec<String>, err: &mut impl Write) -> io::Result<()> {
    let file = path.join(packages::manifest::FILE);
    for problem in problems {
        writeln!(err, "{}: {problem}", file.display())?;
    }
    Ok(())
}

/// The names of the packages that only the tests of the program can reach (PKG-18).
fn only_for_tests(found: &[Found]) -> Vec<String> {
    let Some(program) = found.first() else {
        return Vec::new();
    };
    let normal = program
        .dependencies
        .iter()
        .filter(|dependency| dependency.used == Used::Everywhere)
        .map(|dependency| dependency.package);
    let all = program
        .dependencies
        .iter()
        .map(|dependency| dependency.package);
    let normal = reachable(found, normal);
    let all = reachable(found, all);
    let names = found.iter().enumerate();
    let mut names: Vec<String> = names
        .filter(|(index, _)| all.contains(index) && !normal.contains(index))
        .filter_map(|(_, package)| package.name.clone())
        .collect();
    names.sort();
    names
}

/// The packages that can be reached from `starts` through their dependencies.
fn reachable(found: &[Found], starts: impl IntoIterator<Item = usize>) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut queue: Vec<usize> = starts.into_iter().collect();
    while let Some(index) = queue.pop() {
        if !seen.insert(index) {
            continue;
        }
        let Some(package) = found.get(index) else {
            continue;
        };
        let dependencies = package
            .dependencies
            .iter()
            .map(|dependency| dependency.package);
        queue.extend(dependencies);
    }
    seen
}

/// Finds the packages of `target`, and compares those from Git with `asterion.lock` (PKG-08).
/// `None` if something is wrong with them, which is then reported.
fn find(target: &Target<'_>, mode: Mode, err: &mut impl Write) -> io::Result<Option<Vec<Found>>> {
    if let Target::Program(path) = target
        && disk::is_file(path)
        && !disk::is_source(path)
    {
        let message = "this is not an `.ast` file or the folder of a program, which comes first: \
                       what the program gets comes after it, as in `asterion run . file.txt`";
        writeln!(err, "{}: {message}", path.display())?;
        return Ok(None);
    }
    let packages = match target {
        Target::Program(path) => packages::search::find(path),
        Target::Fetched {
            folder,
            checkout,
            lock,
        } => packages::search::find_fetched(folder, checkout, lock),
    };
    let packages = match packages {
        Ok(packages) => packages,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(None);
        }
    };
    // The packages of a workspace have to agree before one of them is built, or the first one
    // that is built would decide what `asterion.lock` says.
    let disagreement = match target {
        Target::Program(path) => update::sharing_problem(path),
        Target::Fetched { .. } => None,
    };
    if let Some(problem) = disagreement {
        writeln!(err, "{problem}")?;
        return Ok(None);
    }
    if let Err(error) = lock::check(&packages.lock, &packages.fetched, mode) {
        writeln!(err, "{error}")?;
        return Ok(None);
    }
    Ok(Some(packages.found))
}

/// Reads the source files of the package at `path`. `None` if one of them cannot be read.
pub(crate) fn sources(
    path: &Path,
    files: Files,
    err: &mut impl Write,
) -> io::Result<Option<Vec<Source>>> {
    let root = root(path);
    // The modules in `tests/` next to `src/` have paths that start with `tests/`.
    let tests = path.join("tests");
    let src_tests = root.join("tests");
    let has_tests = files == Files::WithTests && root != path && disk::is_folder(&tests);
    // Without the test files, nothing has the same path.
    if has_tests && disk::is_folder(&src_tests) {
        let message = "this package has both `src/tests` and `tests`, whose modules both start \
                       with `tests/`: rename the folder `src/tests`";
        writeln!(err, "{}: {message}", path.display())?;
        return Ok(None);
    }
    let folders = [
        (root.clone(), root.clone(), Origin::Source),
        (tests, path.to_owned(), Origin::Tests),
    ];
    let count = if has_tests { 2 } else { 1 };
    let mut sources = Vec::new();
    for (folder, root, origin) in folders.iter().take(count) {
        let found = match disk::source_files(folder) {
            Ok(found) => found,
            Err(error) => {
                writeln!(err, "{}: {error}", folder.display())?;
                return Ok(None);
            }
        };
        for file in &found {
            // A single file is the program, whatever it is called (PRG-01).
            let is_program = files == Files::Program && file == folder;
            let module = if is_program {
                "main".to_owned()
            } else {
                module(file, root)
            };
            let test_module = *origin == Origin::Tests || has_test_name(&module);
            if files == Files::Program && test_module {
                continue;
            }
            let Some(text) = text::read(file, err)? else {
                return Ok(None);
            };
            sources.push(Source {
                path: file.to_string_lossy().into_owned(),
                module,
                text,
                origin: *origin,
            });
        }
    }
    Ok(Some(sources))
}

/// The folder that the paths of modules start from (MOD-01), or a single file.
pub(crate) fn root(path: &Path) -> PathBuf {
    let src = path.join("src");
    if src.is_dir() { src } else { path.to_owned() }
}

/// The folder of the package at `path` that contains its files of foreign code.
fn folder(path: &Path) -> PathBuf {
    around(&root(path))
}

/// The folder `path`, or the one that the file `path` is in.
fn around(path: &Path) -> PathBuf {
    if path.is_dir() {
        return path.to_owned();
    }
    let parent = path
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
    fn path(&self, places: &[Place]) -> PathBuf {
        let folder = self.place(places).map(|place| &*place.foreign);
        folder.unwrap_or(Path::new(".")).join(self.file)
    }

    /// Where its package is.
    fn place<'places>(&self, places: &'places [Place]) -> Option<&'places Place> {
        places.get(self.package).or(places.first())
    }

    /// The content of the file.
    pub(crate) fn read(&self, places: &[Place]) -> io::Result<Vec<u8>> {
        let folder = self.place(places).map(|place| &*place.folder);
        disk::read_inside(folder.unwrap_or(Path::new(".")), &self.path(places))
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
        if let Err(error) = function.read(places) {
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

/// Reports that a program cannot start, because it is a library (PRG-01).
pub(crate) fn no_main(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let place = if disk::is_file(path) {
        ""
    } else {
        " in `main.ast`"
    };
    let path = path.display();
    writeln!(err, "{path}: a program needs a function `main`{place}")?;
    Ok(ExitCode::FAILURE)
}
