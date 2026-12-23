//! `asterion check`: the errors and warnings of a program, its tests, and the examples in its
//! comments, without building it (ARC-31).

use std::collections::BTreeSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_compile::{Compilation, Indexed, Library};
use asterion_diag::Severity;
use asterion_render::Sources;
use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::build::foreign::{self, Wanted};
use crate::changes::api;
use crate::packages::lock::Mode;
use crate::packages::{manifest, workspace};
use crate::program::{self, Files, Request, Session, Target, Trust, library};
use crate::tools::watch;
use crate::{command_line, disk, text};

/// What `asterion check` accepts.
pub(crate) fn command() -> Command {
    Command::new("check")
        .about("Shows the errors and warnings of a program and its tests, without building it")
        .arg(command_line::program_argument())
        .arg(watch::flag())
        .arg(
            Arg::new("deny-warnings")
                .long("deny-warnings")
                .action(ArgAction::SetTrue)
                .help("Fails if there is a warning, for a check of every change"),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .action(ArgAction::SetTrue)
                .help("Writes each problem as a line of JSON, for other programs"),
        )
}

/// How the problems are written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// For a person, on the standard error.
    Text,
    /// For a program, on the standard output.
    Json,
}

/// What was found so far.
struct Found {
    form: Form,
    /// The file that was asked about, if it is only one of its package, or the folder of a library.
    only: Option<PathBuf>,
    files: BTreeSet<String>,
    errors: usize,
    warnings: usize,
    /// Whether something is wrong that no diagnostic says, such as a mistake in `asterion.toml`.
    has_other: bool,
}

/// Checks the program, the workspace, or the file that the arguments name.
pub(crate) fn run(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let path = command_line::program_path(arguments);
    let err = &mut text::errors();
    let library = library_around(path);
    let package = package_around(path);
    let is_part = package.is_some() || library.is_some();
    let mut found = Found {
        form: if arguments.get_flag("json") {
            Form::Json
        } else {
            Form::Text
        },
        only: is_part.then(|| disk::full_path(path)).transpose()?,
        files: BTreeSet::new(),
        errors: 0,
        warnings: 0,
        has_other: false,
    };
    if let Some(folder) = library {
        found.look_at_library(&folder, err)?;
        return found.end(arguments, err);
    }
    let programs = match workspace::programs(package.as_deref().unwrap_or(path)) {
        Ok(programs) => programs,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    // The programs of a workspace share the standard library.
    let session = Session::new();
    for program in &programs {
        found.look_at(program, &session, err)?;
    }
    found.end(arguments, err)
}

impl Found {
    /// Checks one package.
    fn look_at(&mut self, path: &Path, library: &Session, err: &mut impl Write) -> io::Result<()> {
        let request = Request {
            mode: Mode::Keep,
            files: Files::Everything,
            trust: Trust::Checked,
            target: None,
            code: program::Code::Plain,
            library,
        };
        let compiled = program::compile_silently(&Target::Program(path), &request, err)?;
        let Some(compiled) = compiled else {
            self.has_other = true;
            return Ok(());
        };
        self.files.extend(compiled.files.iter().cloned());
        self.write(&compiled.compilation, library, err)?;
        let Some(program) = &compiled.compilation.program else {
            return Ok(());
        };
        let functions = program.foreign.iter().map(|function| Wanted {
            name: &function.name,
            file: &function.file,
            package: function.package,
        });
        let is_complete = program::is_trusted(path, &compiled, request.files, err)?
            && foreign::has_foreign_files(functions, &compiled.places, err)?;
        self.has_other |= !is_complete;
        api::warn(path, &compiled.compilation.apis, err)
    }

    /// Checks the standard library in `folder`, as it is there and not as this program brings it.
    fn look_at_library(&mut self, folder: &Path, err: &mut impl Write) -> io::Result<()> {
        let Some(sources) = library::sources(folder, err)? else {
            self.has_other = true;
            return Ok(());
        };
        if let Some(twice) = library::same_module(&sources) {
            writeln!(err, "error: {twice}")?;
            self.has_other = true;
            return Ok(());
        }
        let nothing = BTreeSet::new();
        let compilation = Library::of(sources.clone()).analyze(sources, Indexed::These(&nothing));
        let compilation = compilation.unwrap_or_default();
        self.write(&compilation, &Session::new(), err)?;
        // The files that were asked about: one, those in a folder, or all of them.
        let only = self.only.take();
        for (_, file) in compilation.files.iter() {
            let path = disk::full_path(Path::new(file.path()))?;
            if only.as_ref().is_none_or(|only| path.starts_with(only)) {
                self.files.insert(file.path().to_owned());
            }
        }
        Ok(())
    }

    /// Counts what was found, and says whether that is a failure.
    fn end(&self, arguments: &ArgMatches, err: &mut impl Write) -> io::Result<ExitCode> {
        if !self.files.is_empty() {
            writeln!(err, "{}", self.summary())?;
        }
        let is_denied = arguments.get_flag("deny-warnings") && self.warnings > 0;
        Ok(if self.errors > 0 || self.has_other || is_denied {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        })
    }

    /// Writes the errors and warnings that were not written before.
    fn write(
        &mut self,
        compilation: &Compilation,
        session: &Session,
        err: &mut impl Write,
    ) -> io::Result<()> {
        let sources = Sources {
            files: &compilation.files,
            find_node: &|node| compilation.find(node),
        };
        let color = text::color(&io::stderr());
        for diagnostic in &compilation.diagnostics {
            let report = diagnostic.report();
            if let Some(span) = sources.span(report.location()) {
                let path = disk::full_path(Path::new(sources.files[span.file].path()))?;
                let is_asked_about = self.only.as_ref().is_none_or(|only| path.starts_with(only));
                if !is_asked_about {
                    continue;
                }
            }
            if !session.is_new(diagnostic, &sources) {
                continue;
            }
            match diagnostic.severity() {
                Severity::Error | Severity::InternalError => self.errors += 1,
                Severity::Warning => self.warnings += 1,
            }
            match self.form {
                Form::Text => {
                    let mut shown = String::new();
                    asterion_render::to_terminal(&mut shown, diagnostic, &sources, color)
                        .map_err(io::Error::other)?;
                    writeln!(err, "{shown}")?;
                }
                Form::Json => {
                    let problem = asterion_render::to_json(diagnostic, &sources);
                    writeln!(text::output(), "{problem}")?;
                }
            }
        }
        Ok(())
    }

    /// Such as `2 errors and 1 warning in 12 files`.
    fn summary(&self) -> String {
        let count = |count: usize, name: &str| match count {
            1 => format!("1 {name}"),
            _ => format!("{count} {name}s"),
        };
        let files = match &self.only {
            Some(_) => count(1, "file"),
            None => count(self.files.len(), "file"),
        };
        let problems = match (self.errors, self.warnings) {
            (0, 0) if self.has_other => return format!("the check of {files} failed"),
            (0, 0) => "no problems".to_owned(),
            (errors, 0) => count(errors, "error"),
            (0, warnings) => count(warnings, "warning"),
            (errors, warnings) => {
                format!(
                    "{} and {}",
                    count(errors, "error"),
                    count(warnings, "warning")
                )
            }
        };
        format!("{problems} in {files}")
    }
}

/// The folder of the standard library that `path` belongs to, or that is the `src` in it.
pub(crate) fn library_around(path: &Path) -> Option<PathBuf> {
    library::around(path).or_else(|| library::around(&program::root(path)))
}

/// The folder of the package that the file at `path` is a module of. Such a file is checked as a
/// part of it, as it can import the others.
pub(crate) fn package_around(path: &Path) -> Option<PathBuf> {
    if !disk::is_file(path) {
        return None;
    }
    let full = disk::full_path(path).ok()?;
    // As it was written, if that is enough, for messages with short paths.
    [path, &full].into_iter().find_map(|path| {
        let folder = path
            .ancestors()
            .skip(1)
            .find(|folder| disk::is_file(&folder.join(manifest::FILE)))?;
        let inside = path.strip_prefix(folder).ok()?;
        let is_module = inside.starts_with("src") || inside.starts_with("tests");
        let folder = if folder.as_os_str().is_empty() {
            Path::new(".")
        } else {
            folder
        };
        is_module.then(|| folder.to_owned())
    })
}
