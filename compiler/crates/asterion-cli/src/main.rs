//! The `asterion` command.

mod audit;
mod build;
mod changes;
mod command_line;
#[expect(
    clippy::disallowed_methods,
    reason = "only this module reads and writes files"
)]
mod disk;
mod packages;
mod program;
mod run;
mod test;
mod text;
mod tools;

use std::io::{self, StderrLock, Write};
use std::mem;
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::Library;
use asterion_lsp::Ending;
use clap::ArgMatches;

use crate::build::Aim;
use crate::build::app;
use crate::build::target::{self, Target};
use crate::changes::{commands, proto};
use crate::packages::new::{self, Kind};
use crate::packages::search::nearest::{self, Place};
use crate::packages::search::targets::Purpose;
use crate::packages::{editor, workspace};
use crate::program::Session;
use crate::run::Replace;
use crate::test::{Chosen, OneFile};
use crate::text::Shown;
use crate::tools::watch::{self, Watching};
use crate::tools::{check, completions, doc, fmt};

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        if text::nobody_reads(&error) {
            // As a shell shows a program that `SIGPIPE` ended, which is how other commands end here.
            return ExitCode::from(141);
        }
        // There is no other place to say it if this fails too.
        writeln!(text::errors(), "error: {error}").ok();
        ExitCode::FAILURE
    })
}

/// Runs the command that the arguments name. The error of a disk stops it.
fn run() -> io::Result<ExitCode> {
    let Some(matches) = command_line::matches(disk::arguments().collect())? else {
        return Ok(ExitCode::from(2));
    };
    let (out, err) = (&mut text::output(), &mut text::errors());
    if let Some(watching) = Watching::asked(&matches)? {
        return watching.run(err);
    }
    match matches.subcommand() {
        Some(("new", arguments)) => {
            let name = (arguments.get_one::<String>("name")).map_or("", String::as_str);
            new::new(name, Kind::of(arguments), out, err)
        }
        Some(("check", arguments)) => check::run(arguments),
        Some(("run", arguments)) => run_program(arguments),
        Some(("test", arguments)) => test_program(arguments),
        Some((build::debug::COMMAND, arguments)) => build::debug::run(
            &build::debug::path(arguments)?,
            arguments,
            &mut text::errors(),
        ),
        Some(("dev", arguments)) => dev(arguments),
        Some(("build", arguments)) => build_program(arguments),
        Some(("fmt", arguments)) => fmt::run(arguments, err),
        Some(("doc", arguments)) => doc::run(arguments, out, err),
        Some(("audit", arguments)) => {
            let path = command_line::package_path(arguments)?;
            each(&path, Heading::Output, |path, std, _, err| {
                audit::run(path, audit::files(arguments), std, out, err)
            })
        }
        Some(("update", arguments)) => commands::update(arguments),
        Some(("publish", arguments)) => {
            commands::publish(&command_line::package_path(arguments)?, arguments)
        }
        Some(("api", arguments)) => api(arguments),
        Some(("proto", arguments)) => {
            proto::start(&command_line::package_path(arguments)?, arguments)
        }
        Some(("lsp", _)) => lsp(),
        Some(("completions", arguments)) => completions::run(arguments, out),
        Some((watch::COMMAND, arguments)) => watch::keep(arguments, err),
        Some(_) | None => {
            write!(err, "{}", command_line::command().render_help())?;
            Ok(ExitCode::from(2))
        }
    }
}

/// Runs `asterion build`, for the target that the arguments choose.
fn build_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let asked = target::asked(arguments);
    let path = &command_line::program_path(arguments)?;
    if arguments.get_flag("image") {
        return build_image(path, asked);
    }
    // The page and the service of an app are built together (PKG-30).
    if let Some(code) = app::build_at(path, asked, &mut text::errors())? {
        return Ok(code);
    }
    each(
        path,
        Heading::Errors,
        |path, std, _, err| match target::chosen(path, asked, Purpose::Program, err)? {
            Some(Target::Browser) => build::run(path, std, Aim::Finished, err),
            Some(Target::Native(machine)) => build::native::build(path, machine, std, err),
            None => Ok(ExitCode::FAILURE),
        },
    )
}

/// Runs `asterion build --image`, for the machine that the arguments choose or for all that are
/// installed (PKG-31).
fn build_image(path: &Path, target: Option<Target>) -> io::Result<ExitCode> {
    let machine = match target {
        None => None,
        Some(Target::Native(machine)) => Some(machine),
        Some(Target::Browser) => {
            writeln!(
                text::errors(),
                "error: an image holds an executable, not a page: leave out `--target`, or name a \
                 machine, such as `--target linux-x64`"
            )?;
            return Ok(ExitCode::FAILURE);
        }
    };
    match app::at(path) {
        Ok(None) => each(path, Heading::Errors, |path, std, _, err| {
            build::image::build(path, machine, std, err)
        }),
        Ok(Some(app)) => {
            build::image::build_app(&app, machine, &Session::at(path), &mut text::errors())
        }
        Err(error) => {
            writeln!(text::errors(), "{error}")?;
            Ok(ExitCode::FAILURE)
        }
    }
}

/// Runs `asterion run`, on the target that the arguments choose.
fn run_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let passed = command_line::passed(arguments);
    let (path, err) = (command_line::program_path(arguments)?, &mut text::errors());
    if arguments.get_flag("watch") {
        let message = "`asterion dev` runs a program, and starts it again after each change";
        writeln!(err, "error: `asterion run` has no `--watch`: {message}")?;
        return Ok(ExitCode::from(2));
    }
    // Lines from the standard input run as the package here would.
    let package = if path == Path::new(program::INPUT) {
        nearest::here()
    } else {
        path.clone()
    };
    match target::chosen(&package, target::asked(arguments), Purpose::Program, err)? {
        Some(Target::Browser) => run::run(&path, &passed, err),
        Some(Target::Native(machine)) => build::native::run(&path, machine, &passed, err),
        None => Ok(ExitCode::FAILURE),
    }
}

/// Runs `asterion test`, on the target that the arguments choose. Fails if tests are asked for and no
/// package has one of them.
fn test_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let asked = target::asked(arguments);
    let Place { path, file } = command_line::place(arguments)?;
    let file = match file {
        Some(file) => Some(OneFile {
            module: program::module_of(&path, &file)?,
            path: file,
        }),
        None => None,
    };
    let mut has_any = false;
    let code = each(&path, Heading::Output, |path, std, replace, err| {
        let chosen = Chosen::new(arguments, file.as_ref(), replace);
        let code = match target::chosen(path, asked, Purpose::Tests, err)? {
            Some(Target::Browser) => test::run(path, std, chosen, err)?,
            Some(Target::Native(machine)) => build::native::test(path, machine, std, chosen, err)?,
            None => Some(ExitCode::FAILURE),
        };
        has_any |= code.is_some();
        Ok(code.unwrap_or(ExitCode::SUCCESS))
    })?;
    if has_any || code != ExitCode::SUCCESS {
        return Ok(code);
    }
    Chosen::new(arguments, file.as_ref(), Replace::No).say_none(&mut text::errors())?;
    Ok(ExitCode::FAILURE)
}

/// Runs `asterion api describe`, `check`, or `accept` (PRG-25, PRG-26).
fn api(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let (out, err) = (&mut text::output(), &mut text::errors());
    match arguments.subcommand() {
        Some(("describe", arguments)) => {
            changes::api::describe(&command_line::package_path(arguments)?, out, err)
        }
        Some(("check", arguments)) => {
            changes::api::check(&command_line::package_path(arguments)?, out, err)
        }
        Some(("accept", arguments)) => {
            changes::api::accept(&command_line::package_path(arguments)?, out, err)
        }
        _ => {
            write!(err, "{}", command_line::api_command().render_help())?;
            Ok(ExitCode::from(2))
        }
    }
}

/// Runs `asterion dev` (CMD-08, PKG-22).
fn dev(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let options = build::dev::Options {
        port: arguments.get_one::<u16>("port").copied(),
        api: arguments.get_one::<String>("api").map(String::as_str),
        arguments: command_line::passed(arguments),
    };
    let (out, err) = (&mut text::output(), &mut text::errors());
    build::dev::run(&command_line::program_path(arguments)?, &options, out, err)
}

/// Runs `asterion lsp`: the language server, which speaks with an editor over the standard input
/// and output until the editor ends it (PKG-24).
fn lsp() -> io::Result<ExitCode> {
    let library = Library::for_few().on(disk::cores());
    let input = io::stdin().lock();
    let output = &mut io::stdout().lock();
    match asterion_lsp::serve(input, output, &mut editor::Disk::default(), &library)? {
        Ending::Asked => Ok(ExitCode::SUCCESS),
        Ending::Abrupt => Ok(ExitCode::FAILURE),
    }
}

/// Where the folder of each package of a workspace is written: where the command writes what it
/// did.
#[derive(Clone, Copy)]
enum Heading {
    /// The standard output, as for the results of tests and of `audit`.
    Output,
    /// The standard error, as for the files that a build wrote.
    Errors,
}

/// Runs a command for the program at `path`, or for every package of the workspace there, each
/// under its folder (PKG-04). Ends like the first one that fails.
fn each(
    path: &Path,
    heading: Heading,
    mut run: impl FnMut(
        &Path,
        &Session,
        Replace,
        &mut Shown<StderrLock<'static>>,
    ) -> io::Result<ExitCode>,
) -> io::Result<ExitCode> {
    let err = &mut text::errors();
    let programs = match workspace::programs(path) {
        Ok(programs) => programs,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let is_workspace = programs.first().is_some_and(|program| program != path);
    // The programs of a workspace share the standard library.
    let library = Session::at(path);
    let mut all = ExitCode::SUCCESS;
    for (index, program) in programs.iter().enumerate() {
        let replace = if index + 1 == programs.len() && all == ExitCode::SUCCESS {
            Replace::Yes
        } else {
            Replace::No
        };
        match (is_workspace, heading) {
            (false, _) => {}
            (true, Heading::Errors) => writeln!(err, "{}:", program.display())?,
            (true, Heading::Output) => {
                let mut out = text::output();
                writeln!(out, "{}:", program.display())?;
                out.flush()?;
            }
        }
        let code = run(program, &library, replace, err)?;
        // The first failure is the one that the command ends with.
        if all == ExitCode::SUCCESS {
            all = code;
        }
    }
    // The process ends now, and the system takes all of its memory back faster than piece by piece.
    mem::forget(library);
    Ok(all)
}
