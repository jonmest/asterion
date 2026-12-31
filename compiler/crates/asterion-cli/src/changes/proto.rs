//! `asterion proto`: the modules that a package has for its `.proto` files (PRG-74), and the warning
//! of a build when they do not fit together any more.

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use asterion_proto::Module;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use toml::{Table, Value};

use crate::packages::manifest::{self, ManifestError};
use crate::{disk, text};

/// The keys of `[proto]`.
pub(crate) const KEYS: [&str; 3] = ["folders", "files", "internal"];

/// The folder with the `.proto` files of a package that names no other one.
const FOLDER: &str = "proto";

/// How every module begins that is made from a `.proto` file.
const START: &str = "/// Made by `asterion proto` from `";

/// What `asterion.toml` says about `.proto` files.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    /// Where the files are, from the folder of the package. Imports are looked for in each.
    folders: Vec<String>,
    /// The files that modules are made from. Without any, those in the first folder.
    files: Vec<String>,
    /// Whether what the modules declare is for the package only, which passes on what others need.
    is_internal: bool,
}

/// What to do with the modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Task {
    Write,
    /// Only say which ones are not what the files say.
    Check,
}

/// The command line of `asterion proto`.
pub(crate) fn command() -> Command {
    let path = Arg::new("path")
        .default_value(".")
        .value_parser(value_parser!(PathBuf))
        .help("The folder of the package");
    let check = Arg::new("check")
        .long("check")
        .action(ArgAction::SetTrue)
        .help("Writes nothing, and fails if a module is out of date");
    Command::new("proto")
        .about("Makes modules with records and effects from the `.proto` files of a package")
        .arg(path)
        .arg(check)
}

/// Reads `[proto]`, if the file has it.
pub(crate) fn parse(table: &Table) -> Result<Settings, ManifestError> {
    let table = match table.get("proto") {
        None => return Ok(Settings::default()),
        Some(Value::Table(table)) => table,
        Some(_) => return Err(ManifestError::Value("proto".to_owned())),
    };
    manifest::only_keys(table, "proto")?;
    let list = |key: &str| {
        let wrong = || ManifestError::Value(format!("proto.{key}"));
        let texts = match table.get(key) {
            None => return Ok(Vec::new()),
            Some(Value::Array(texts)) => texts.iter(),
            Some(_) => return Err(wrong()),
        };
        let texts = texts.map(|text| text.as_str().map(str::to_owned).ok_or_else(wrong));
        texts.collect::<Result<Vec<String>, ManifestError>>()
    };
    let is_internal = match table.get("internal") {
        None => false,
        Some(Value::Boolean(is_internal)) => *is_internal,
        Some(_) => return Err(ManifestError::Value("proto.internal".to_owned())),
    };
    Ok(Settings {
        folders: list("folders")?,
        files: list("files")?,
        is_internal,
    })
}

/// Runs `asterion proto` for the package at `path`.
pub(crate) fn start(path: &Path, arguments: &ArgMatches) -> io::Result<ExitCode> {
    let task = if arguments.get_flag("check") {
        Task::Check
    } else {
        Task::Write
    };
    run(path, task, &mut text::output(), &mut text::errors())
}

/// Makes the modules of the package at `path`, or compares them.
fn run(
    path: &Path,
    task: Task,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let changes = match changes(path)? {
        Ok(changes) => changes,
        Err(problem) => {
            writeln!(err, "error[PRG-74]: {problem}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    if task == Task::Check {
        for change in &changes.different {
            writeln!(
                err,
                "{} is out of date: its `.proto` file was changed",
                change.file
            )?;
        }
        for file in &changes.left {
            writeln!(err, "{file} is out of date: its `.proto` file was removed")?;
        }
        if changes.is_empty() {
            writeln!(out, "the modules are up to date with the `.proto` files")?;
            return Ok(ExitCode::SUCCESS);
        }
        writeln!(err, "run `asterion proto` to make them again")?;
        return Ok(ExitCode::FAILURE);
    }
    for change in &changes.different {
        let file = path.join(&change.file);
        if let Some(folder) = file.parent() {
            disk::create_folder(folder)?;
        }
        disk::replace(&file, &change.text)?;
        writeln!(out, "wrote {}", change.file)?;
    }
    for file in &changes.left {
        disk::remove(&path.join(file))?;
        writeln!(out, "removed {file}")?;
    }
    if changes.is_empty() {
        writeln!(out, "nothing changed")?;
    }
    Ok(ExitCode::SUCCESS)
}

/// During a build: a warning if a module is out of date: its `.proto` file was changed.
pub(crate) fn warn(path: &Path, err: &mut impl Write) -> io::Result<()> {
    if disk::is_file(path) || !disk::is_file(&path.join(manifest::FILE)) {
        return Ok(());
    }
    match changes(path)? {
        Ok(changes) => {
            let gone = changes.left.iter();
            let files = changes.different.iter().map(|change| &change.file);
            for file in files.chain(gone) {
                writeln!(
                    err,
                    "warning: `{file}` is out of date, because the `.proto` files were changed: \
                     run `asterion proto` (PRG-74)"
                )?;
            }
            Ok(())
        }
        // A package without `.proto` files has nothing to compare.
        Err(Failed::Nothing(_)) => Ok(()),
        Err(problem) => writeln!(err, "warning: {problem} (PRG-74)"),
    }
}

/// Why no modules can be made.
#[derive(Debug)]
enum Failed {
    /// There are no `.proto` files, with the folder where they would be.
    Nothing(String),
    /// A folder or a file of `[proto]` that is not there.
    Missing(String),
    /// The message about a mistake in `asterion.toml`.
    Manifest(String),
    Proto(asterion_proto::Problem),
    /// A name in the file that `asterion fmt` cannot read, with the module.
    Unreadable(String),
    /// A module that a person wrote is where one has to be made.
    Taken(String),
}

impl Display for Failed {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Nothing(folder) => write!(
                f,
                "there is no `.proto` file in `{folder}`: put them there, or name another folder \
                 with `folders` under `[proto]` in `{}`",
                manifest::FILE
            ),
            Self::Missing(name) => write!(
                f,
                "there is no `{name}`, which `[proto]` in `{}` names",
                manifest::FILE
            ),
            Self::Manifest(message) => write!(f, "{message}"),
            Self::Proto(problem) => write!(f, "{problem}"),
            Self::Unreadable(path) => write!(f, "`{path}` cannot be the name of a module"),
            Self::Taken(path) => write!(
                f,
                "`asterion proto` would overwrite `{path}`, which it did not make: rename that \
                 file or the `.proto` file"
            ),
        }
    }
}

/// How the modules of a package differ from what its `.proto` files say.
#[derive(Debug, Default)]
struct Changes {
    /// Those that are different or not there.
    different: Vec<Change>,
    /// The files of modules whose `.proto` files are gone.
    left: Vec<String>,
}

/// A module that is out of date: its `.proto` file was changed.
#[derive(Debug)]
struct Change {
    /// Its file, from the folder of the package.
    file: String,
    /// What it should have.
    text: String,
}

impl Changes {
    fn is_empty(&self) -> bool {
        self.different.is_empty() && self.left.is_empty()
    }
}

fn changes(path: &Path) -> io::Result<Result<Changes, Failed>> {
    let settings = match settings(path)? {
        Ok(settings) => settings,
        Err(error) => return Ok(Err(error)),
    };
    let modules = match made(path, &settings)? {
        Ok(modules) => modules,
        Err(problem) => return Ok(Err(problem)),
    };
    let mut changes = Changes::default();
    let mut names = Vec::new();
    for module in modules {
        let module = if settings.is_internal {
            module.internal()
        } else {
            module
        };
        let Ok(text) = asterion_fmt::format(&module.text) else {
            return Ok(Err(Failed::Unreadable(module.path)));
        };
        let file = format!("src/{}.ast", module.path);
        let place = path.join(&file);
        let before = if disk::exists(&place)? {
            disk::read(&place)?
        } else {
            Vec::new()
        };
        if before == text.as_bytes() {
            // Nothing to do.
        } else if !before.is_empty() && !before.starts_with(START.as_bytes()) {
            return Ok(Err(Failed::Taken(file)));
        } else {
            changes.different.push(Change {
                file: file.clone(),
                text,
            });
        }
        names.push(place);
    }
    let source = path.join("src");
    let all = if disk::is_folder(&source) {
        disk::source_files(&source)?
    } else {
        Vec::new()
    };
    let others = all.into_iter().filter(|file| !names.contains(file));
    for file in others {
        if disk::read(&file)?.starts_with(START.as_bytes()) {
            let name = file.strip_prefix(path).unwrap_or(&file);
            changes.left.push(name.display().to_string());
        }
    }
    Ok(Ok(changes))
}

fn settings(path: &Path) -> io::Result<Result<Settings, Failed>> {
    let file = path.join(manifest::FILE);
    let text = String::from_utf8_lossy(&disk::read(&file)?).into_owned();
    // The other commands say what is wrong with the rest of the file.
    let settings = match text.parse::<Table>() {
        Ok(table) => parse(&table),
        Err(_) => manifest::parse(&text).map(|_| Settings::default()),
    };
    Ok(settings.map_err(|error| Failed::Manifest(error.mistake().shown(&file, &text))))
}

/// The modules for the `.proto` files of the package at `path`.
fn made(path: &Path, settings: &Settings) -> io::Result<Result<Vec<Module>, Failed>> {
    let usual = [FOLDER.to_owned()];
    let folders = if settings.folders.is_empty() {
        &usual[..]
    } else {
        &settings.folders
    };
    let mut files = BTreeMap::new();
    let mut wanted = Vec::new();
    for (place, name) in folders.iter().enumerate() {
        let folder = path.join(name);
        if !disk::is_folder(&folder) {
            let is_usual = settings.folders.is_empty();
            let name = name.clone();
            return Ok(Err(if is_usual {
                Failed::Nothing(name)
            } else {
                Failed::Missing(name)
            }));
        }
        for file in disk::all_files(&folder)? {
            let is_proto = file.extension().is_some_and(|ending| ending == "proto");
            let Some(name) = name_in(&folder, &file).filter(|_| is_proto) else {
                continue;
            };
            if place == 0 {
                wanted.push(name.clone());
            }
            // The first folder that has a file wins.
            files.entry(name).or_insert(file);
        }
    }
    if !settings.files.is_empty() {
        wanted.clone_from(&settings.files);
    }
    if let Some(missing) = wanted.iter().find(|name| !files.contains_key(*name)) {
        return Ok(Err(Failed::Missing(missing.clone())));
    }
    if wanted.is_empty() {
        let first = folders.first().cloned().unwrap_or_default();
        return Ok(Err(Failed::Nothing(first)));
    }
    let load = |name: &str| {
        let bytes = disk::read(files.get(name)?).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    };
    Ok(asterion_proto::make(&wanted, &load).map_err(Failed::Proto))
}

/// The path of a file in a folder as an import names it, with `/` on every system.
fn name_in(folder: &Path, file: &Path) -> Option<String> {
    let parts = file.strip_prefix(folder).ok()?.components();
    let parts: Option<Vec<&str>> = parts
        .map(|part| match part {
            Component::Normal(name) => name.to_str(),
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::ParentDir => None,
        })
        .collect();
    Some(parts?.join("/"))
}
