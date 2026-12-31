//! Compiles the program in a folder.

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use asterion_compile::{Compilation, Package, PackageTarget, PackageTargets, Used};
use asterion_diag::Severity;
use asterion_render::Sources;

use crate::build::packed;
use crate::packages::lock::{self, Mode};
use crate::packages::offers;
use crate::packages::search::{self, Found};
use crate::packages::update;
use crate::packages::version::{Requirement, Version};
use crate::program::input::{self, Own};
use crate::program::session::Session;
use crate::program::sources::{self, Files};
use crate::{audit, disk, packages, text};

/// A program after compiling.
pub(crate) struct Compiled {
    /// What the compiler made of it. There is no program if it has errors.
    pub(crate) compilation: Compilation,
    /// The paths of its own files, as messages show them.
    pub(crate) files: Vec<String>,
    /// Its packages, in the order that the compiler got them in.
    pub(crate) places: Vec<Place>,
    /// The version that its `asterion.toml` gives it.
    pub(crate) version: Option<Version>,
    /// The versions of `asterion` that it is for (PKG-33).
    pub(crate) asterion: Option<Requirement>,
    /// What it is compiled for (PKG-03).
    pub(crate) targets: PackageTargets,
    /// The dependencies that its `asterion.toml` names, with what they may use (PKG-11).
    pub(crate) lines: Vec<audit::Line>,
    /// The packages that only its tests can reach (PKG-18).
    pub(crate) only_for_tests: Vec<String>,
    /// The system effects that it needs of its dependencies (PKG-11).
    pub(crate) needs: Vec<audit::Need>,
    /// The hash of the source files and the packed files that were read (PKG-19).
    pub(crate) read: String,
}

/// Where a package is.
pub(crate) struct Place {
    pub(crate) name: Option<String>,
    /// Its folder, or the one around a single file.
    pub(crate) folder: PathBuf,
    /// The folder with its modules, its files of foreign code, and its packed files.
    pub(crate) foreign: PathBuf,
    pub(crate) version: Option<Version>,
    /// The versions of `asterion` that it is for (PKG-33).
    asterion: Option<Requirement>,
}

impl Place {
    fn of(package: &Found) -> Self {
        Self {
            name: package.name.clone(),
            folder: sources::around(&package.folder),
            foreign: sources::folder(&package.folder),
            version: package.version.clone(),
            asterion: package.asterion.clone(),
        }
    }
}

/// Compiles the program at `path` with `library` for `target`, if a command chose one, and shows
/// its problems. `None` if its files cannot be read.
pub(crate) fn compile(
    path: &Path,
    target: Option<PackageTarget>,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let request = Request {
        mode: Mode::Keep,
        files: Files::Program,
        allows: Allows::Checked,
        target,
        code: Code::Plain,
        library,
    };
    compile_files(&Target::Program(path), &request, err)
}

/// Compiles the program at `path` together with its test files (MOD-03).
pub(crate) fn compile_tests(
    path: &Path,
    target: PackageTarget,
    code: Code,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let request = Request {
        mode: Mode::Keep,
        files: Files::WithTests,
        allows: Allows::Checked,
        target: Some(target),
        code,
        library,
    };
    compile_files(&Target::Program(path), &request, err)
}

/// Where the package to compile is.
pub(crate) enum Target<'disk> {
    /// The program with this text, as the `main` of the package in `folder`, if there is one.
    Input {
        text: &'disk str,
        folder: &'disk Path,
    },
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
            Self::Input { folder, .. } | Self::Fetched { folder, .. } => folder,
        }
    }
}

/// What the compiled code does besides its work.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    /// Nothing.
    Plain,
    /// Nobody runs it, so it can lack what it calls of the standard library.
    Unused,
    /// It notes where it was (CMD-03).
    Covered,
    /// Every variable keeps its name and its value, for a debugger (PRG-76).
    Named,
}

/// How a package is compiled.
#[derive(Clone, Copy)]
pub(crate) struct Request<'library> {
    pub(crate) mode: Mode,
    pub(crate) files: Files,
    pub(crate) allows: Allows,
    /// The target that a command was told to use, or uses (PKG-03).
    pub(crate) target: Option<PackageTarget>,
    pub(crate) code: Code,
    /// The standard library, which the compilations of one process share.
    pub(crate) library: &'library Session,
}

/// Whether it is checked what the dependencies may use (PKG-11).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Allows {
    /// Report what `allows` is missing, and what it has too much.
    Checked,
    /// Leave the check to the caller.
    Skipped,
}

/// Compiles the program at `path`. With `Mode::Leave`, its `asterion.lock` and what its dependencies
/// may use are not looked at, which is for a package that is only compared and never runs.
pub(crate) fn compile_as(
    path: &Path,
    mode: Mode,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let request = Request {
        mode,
        files: Files::Program,
        allows: Allows::Checked,
        target: None,
        code: Code::Plain,
        library,
    };
    compile_files(&Target::Program(path), &request, err)
}

/// Compiles the package from Git in `folder`, which is inside `checkout`, with the lock file of
/// the program in `lock`. With `Mode::Leave`, what its dependencies may use is not looked at.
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
        allows: Allows::Checked,
        target: None,
        code: Code::Plain,
        library: &Session::new(),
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

/// Compiles a package, and shows its problems. `None` if its files cannot be read, or if a dependency
/// uses what the package does not allow.
pub(crate) fn compile_files(
    target: &Target<'_>,
    request: &Request<'_>,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let Some(compiled) = compile_silently(target, request, err)? else {
        return Ok(None);
    };
    let compilation = &compiled.compilation;
    let sources = Sources {
        files: &compilation.files,
        find_node: &|node| compilation.find(node),
    };
    let new = compilation.diagnostics.iter();
    let new = new.filter(|diagnostic| request.library.is_new(diagnostic, &sources));
    let new: Vec<_> = new.collect();
    text::show_all(new.iter().copied(), &sources, err)?;
    let has_new_error = new.iter().any(|one| one.severity() != Severity::Warning);
    if compilation.program.is_none() && !has_new_error {
        let folder = target.folder().display();
        writeln!(err, "{folder}: this uses a package with the errors above")?;
    }
    let is_checked = request.mode != Mode::Leave && request.allows == Allows::Checked;
    if is_checked && !is_allowed(target.folder(), &compiled, err)? {
        return Ok(None);
    }
    Ok(Some(compiled))
}

/// Whether the `asterion.toml` in `folder` allows what the dependencies do in the program (PKG-11). Says
/// what it does not.
pub(crate) fn is_allowed(
    folder: &Path,
    compiled: &Compiled,
    err: &mut impl Write,
) -> io::Result<bool> {
    if compiled.compilation.program.is_none() || compiled.lines.is_empty() {
        return Ok(true);
    }
    let file = folder.join(packages::manifest::FILE);
    let text = String::from_utf8_lossy(&disk::read(&file)?).into_owned();
    let problems = audit::problems(compiled, &text);
    for problem in &problems {
        writeln!(err, "{}\n", problem.shown(&file, &text))?;
    }
    Ok(problems.is_empty())
}

/// Compiles a package, and leaves its problems to the caller. `None` if its files cannot be read,
/// which is said.
pub(crate) fn compile_silently(
    target: &Target<'_>,
    request: &Request<'_>,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    match find(target, request.mode, err)? {
        Some(found) => compile_found(target, request, found, err),
        None => Ok(None),
    }
}

/// The same with the packages that were `found` for `target`.
pub(crate) fn compile_found(
    target: &Target<'_>,
    request: &Request<'_>,
    found: Vec<Found>,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let mut packages = Vec::new();
    let mut places = Vec::new();
    let lines = audit::lines(&found);
    let only_for_tests = only_for_tests(&found);
    for (offers, package) in offers::all(&found).into_iter().zip(found) {
        let files = files_of(request.files, &packages);
        let own = match target {
            Target::Input { text, .. } if packages.is_empty() => {
                input::own(&package.folder, text, err)?
            }
            Target::Input { .. } | Target::Program(_) | Target::Fetched { .. } => {
                let sources = sources::sources(&package.folder, files, err)?;
                sources.map(|sources| Own {
                    excerpts: match files {
                        Files::Program => Vec::new(),
                        Files::WithTests | Files::Everything => sources::examples(&sources),
                    },
                    sources,
                })
            }
        };
        let Some(Own { sources, excerpts }) = own else {
            return Ok(None);
        };
        places.push(Place::of(&package));
        // Only the program itself is for what a command was told to use.
        let asked = request.target.filter(|_| packages.is_empty());
        packages.push(Package {
            name: package.name,
            line: package.version.as_ref().map(Version::line),
            dependencies: package.dependencies,
            layers: package.layers,
            targets: package.targets.or_asked(asked),
            offers,
            is_fetched: package.is_fetched,
            sources,
            excerpts,
        });
    }
    let is_empty = |package: &Package| package.sources.is_empty() && package.excerpts.is_empty();
    if packages.first().is_none_or(is_empty) {
        return no_files(target.folder(), err);
    }
    let targets = packages.first().map(|package| package.targets.clone());
    let own = packages.iter().take(1).flat_map(|package| &package.sources);
    let files = own.map(|source| source.path.clone()).collect();
    let (compilation, read) = packed::compile(request, packages, &places);
    Ok(Some(Compiled {
        needs: audit::needs(&compilation, &lines, request.files),
        version: places.first().and_then(|place| place.version.clone()),
        asterion: places.first().and_then(|place| place.asterion.clone()),
        compilation,
        files,
        places,
        targets: targets.unwrap_or_default(),
        lines,
        only_for_tests,
        read,
    }))
}

/// Reports that the package in `folder` has no code.
fn no_files(folder: &Path, err: &mut impl Write) -> io::Result<Option<Compiled>> {
    let new = text::no_package(folder);
    let folder = sources::root(folder).display().to_string();
    writeln!(err, "{folder}: there are no `.ast` files here{new}").map(|()| None)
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
pub(crate) fn reachable(
    found: &[Found],
    starts: impl IntoIterator<Item = usize>,
) -> BTreeSet<usize> {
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
        Target::Input { .. } => search::find(target.folder()),
        Target::Program(path) => search::find(path),
        Target::Fetched {
            folder,
            checkout,
            lock,
        } => search::find_fetched(folder, checkout, lock),
    };
    let packages = match packages {
        Ok(packages) => packages,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(None);
        }
    };
    // A package that is only compared never runs, and an earlier version is for an earlier `asterion`.
    let other = search::other_asterion(&packages.found).filter(|_| mode != Mode::Leave);
    if let Some(problem) = other {
        writeln!(err, "{problem}")?;
        return Ok(None);
    }
    // The packages of a workspace have to agree before one of them is built, or the first one
    // that is built would decide what `asterion.lock` says.
    let disagreement = match target {
        Target::Input { .. } => update::sharing_problem(target.folder()),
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
