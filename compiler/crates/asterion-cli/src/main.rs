//! The `asterion` command.

mod audit;
mod build;
mod changes;
#[expect(
    clippy::disallowed_methods,
    reason = "only this module reads and writes files"
)]
mod disk;
mod explain;
mod fmt;
mod packages;
mod program;
mod run;
mod test;
mod text;

use std::io::{self, StderrLock, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::LazyLock;

use asterion_compile::Library;
use asterion_lsp::Ending;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};

use crate::build::app;
use crate::build::target::{self, Target};
use crate::changes::{commands, proto};
use crate::packages::new::{self, Kind};
use crate::packages::search::targets::Purpose;
use crate::packages::{editor, workspace};
use crate::run::Replace;
use crate::test::Chosen;
use crate::text::Shown;

/// What `asterion --version` says after the name (ARC-30). The recipes that build an `asterion` to
/// install set `ASTERION_BUILT_FROM` to a commit and its date.
static VERSION: LazyLock<String> = LazyLock::new(|| {
    version(
        env!("CARGO_PKG_VERSION"),
        option_env!("ASTERION_BUILT_FROM"),
    )
});

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        // There is no other place to say it if this fails too.
        writeln!(text::errors(), "error: {error}").ok();
        ExitCode::FAILURE
    })
}

/// Runs the command that the arguments name. The error of a disk stops it.
fn run() -> io::Result<ExitCode> {
    let matches = command().get_matches();
    if let Some(("explain", arguments)) = matches.subcommand() {
        let id = (arguments.get_one::<String>("rule")).map_or("", String::as_str);
        return explain::run(id, &mut text::output(), &mut text::errors());
    }
    if let Some(("fmt", arguments)) = matches.subcommand() {
        let paths = arguments.get_many::<PathBuf>("paths").into_iter().flatten();
        let mode = if arguments.get_flag("check") {
            fmt::Mode::Check
        } else {
            fmt::Mode::Write
        };
        return fmt::run(paths, mode, &mut text::errors());
    }
    if let Some(code) = start(&matches)? {
        return Ok(code);
    }
    if let Some(("audit", arguments)) = matches.subcommand() {
        let out = &mut text::output();
        return each(
            program_path(arguments),
            Heading::Output,
            |path, std, _, err| audit::run(path, audit::files(arguments), std, out, err),
        );
    }
    if let Some((build::debug::COMMAND, arguments)) = matches.subcommand() {
        return build::debug::run(program_path(arguments), arguments, &mut text::errors());
    }
    if let Some(("dev", arguments)) = matches.subcommand() {
        return dev(arguments);
    }
    if let Some((app::COMMAND, arguments)) = matches.subcommand() {
        return app::keep(arguments, &mut text::errors());
    }
    if let Some(("lsp", _)) = matches.subcommand() {
        return lsp();
    }
    if let Some(("build", arguments)) = matches.subcommand() {
        return build_program(arguments);
    }
    if let Some(("run", arguments)) = matches.subcommand() {
        return run_program(arguments);
    }
    if let Some(("publish", arguments)) = matches.subcommand() {
        return commands::publish(program_path(arguments), arguments);
    }
    if let Some(("api", arguments)) = matches.subcommand() {
        return api(arguments);
    }
    if let Some(("proto", arguments)) = matches.subcommand() {
        return proto::start(program_path(arguments), arguments);
    }
    if let Some(("test", arguments)) = matches.subcommand() {
        return test_program(arguments);
    }
    if let Some(("update", arguments)) = matches.subcommand() {
        return commands::update(arguments);
    }
    write!(text::errors(), "{}", command().render_help())?;
    Ok(ExitCode::from(2))
}

/// Runs `asterion build`, for the target that the arguments choose.
fn build_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let asked = target::asked(arguments);
    let path = program_path(arguments);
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
            Some(Target::Browser) => build::run(path, std, err),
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
            build::image::build_app(&app, machine, &Library::for_few(), &mut text::errors())
        }
        Err(error) => {
            writeln!(text::errors(), "{error}")?;
            Ok(ExitCode::FAILURE)
        }
    }
}

/// Runs `asterion run`, on the target that the arguments choose.
fn run_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let passed = arguments.get_many::<String>("arguments");
    let passed: Vec<String> = passed.into_iter().flatten().cloned().collect();
    let (path, err) = (program_path(arguments), &mut text::errors());
    match target::chosen(path, target::asked(arguments), Purpose::Program, err)? {
        Some(Target::Browser) => run::run(path, &passed, err),
        Some(Target::Native(machine)) => build::native::run(path, machine, &passed, err),
        None => Ok(ExitCode::FAILURE),
    }
}

/// Runs `asterion test`, on the target that the arguments choose.
fn test_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let (path, asked) = (program_path(arguments), target::asked(arguments));
    each(path, Heading::Output, |path, std, replace, err| {
        let chosen = Chosen::new(arguments, replace);
        match target::chosen(path, asked, Purpose::Tests, err)? {
            Some(Target::Browser) => test::run(path, std, chosen, err),
            Some(Target::Native(machine)) => build::native::test(path, machine, std, chosen, err),
            None => Ok(ExitCode::FAILURE),
        }
    })
}

/// Runs `asterion new` or `asterion init`, if it is one of them (PKG-20).
fn start(matches: &ArgMatches) -> io::Result<Option<ExitCode>> {
    let kind = |arguments: &ArgMatches| {
        if arguments.get_flag("library") {
            Kind::Library
        } else if arguments.get_flag("page") {
            Kind::Page
        } else {
            Kind::Program
        }
    };
    let (out, err) = (&mut text::output(), &mut text::errors());
    match matches.subcommand() {
        Some(("new", arguments)) => {
            let name = (arguments.get_one::<String>("name")).map_or("", String::as_str);
            let kind = if arguments.get_flag("app") {
                Kind::App
            } else {
                kind(arguments)
            };
            new::new(name, kind, out, err).map(Some)
        }
        Some(("init", arguments)) => new::init(kind(arguments), out, err).map(Some),
        _ => Ok(None),
    }
}

/// Runs `asterion api describe`, `check`, or `accept` (PRG-25, PRG-26).
fn api(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let (out, err) = (&mut text::output(), &mut text::errors());
    match arguments.subcommand() {
        Some(("describe", arguments)) => changes::api::describe(program_path(arguments), out, err),
        Some(("check", arguments)) => changes::api::check(program_path(arguments), out, err),
        Some(("accept", arguments)) => changes::api::accept(program_path(arguments), out, err),
        _ => {
            write!(err, "{}", api_command().render_help())?;
            Ok(ExitCode::from(2))
        }
    }
}

/// Runs `asterion dev` (PKG-22).
fn dev(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let options = build::dev::Options {
        port: arguments.get_one::<u16>("port").copied(),
        api: arguments.get_one::<String>("api").map(String::as_str),
    };
    let (out, err) = (&mut text::output(), &mut text::errors());
    build::dev::run(program_path(arguments), &options, out, err)
}

/// Runs `asterion lsp`: the language server, which speaks with an editor over the standard input
/// and output until the editor ends it (PKG-24).
fn lsp() -> io::Result<ExitCode> {
    let library = Library::for_few();
    let input = io::stdin().lock();
    let output = &mut io::stdout().lock();
    match asterion_lsp::serve(input, output, &mut editor::Disk, &library)? {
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
        &Library,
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
    let library = Library::for_few();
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
    Ok(all)
}

/// The command line: what `asterion` accepts.
fn command() -> Command {
    Command::new("asterion")
        .version(VERSION.as_str())
        .about("The Asterion compiler and tools")
        .arg_required_else_help(true)
        .arg(color_argument())
        .subcommand(api_command())
        .subcommand(audit_command())
        .subcommand(
            about_program(
                "build",
                "Writes a program into `dist`: an executable, or JavaScript for a page",
            )
            .arg(target::argument())
            .arg(image_flag()),
        )
        .subcommand(build::debug::command(program_argument()))
        .subcommand(build::dev::command())
        .subcommand(explain::command())
        .subcommand(
            Command::new("fmt")
                .about("Formats Asterion code in the official style")
                .arg(
                    Arg::new("paths")
                        .num_args(0..)
                        .default_value(".")
                        .value_parser(value_parser!(PathBuf))
                        .help("Files, or folders with `.ast` files"),
                )
                .arg(
                    Arg::new("check")
                        .long("check")
                        .action(ArgAction::SetTrue)
                        .help("Changes nothing, and fails if a file is not formatted"),
                ),
        )
        .subcommand(init_command())
        .subcommand(app::command())
        .subcommand(lsp_command())
        .subcommand(new_command())
        .subcommand(proto::command())
        .subcommand(commands::publish_command().arg(program_argument()))
        .subcommand(
            Command::new("run")
                .about("Runs a program")
                .arg(program_argument())
                .arg(target::argument())
                .arg(
                    Arg::new("arguments")
                        .num_args(0..)
                        .trailing_var_arg(true)
                        .allow_hyphen_values(true)
                        .help("What the program gets as its arguments"),
                ),
        )
        .subcommand(test::with_arguments(
            about_program("test", "Runs the tests of a program").arg(target::argument()),
        ))
        .subcommand(commands::update_command())
}

/// Whether messages have colors, for every command.
fn color_argument() -> Arg {
    Arg::new("color")
        .long("color")
        .global(true)
        .value_parser(["auto", "always", "never"])
        .default_value("auto")
        .help("Colors in messages: `auto` in a terminal unless `NO_COLOR` is set")
}

/// A command that gets only the folder of a program.
fn about_program(name: &'static str, about: &'static str) -> Command {
    Command::new(name).about(about).arg(program_argument())
}

fn api_command() -> Command {
    Command::new("api")
        .about("Describes the APIs of a package, and compares them with the accepted ones")
        .subcommand_required(true)
        .subcommand(about_package(
            "describe",
            "Writes what other programs see of the APIs of the package",
        ))
        .subcommand(about_package(
            "check",
            "Compares the APIs with `api.lock`, and fails on every difference",
        ))
        .subcommand(about_package(
            "accept",
            "Writes the APIs to `api.lock`, unless older callers cannot use a change",
        ))
}

/// A command that gets only the folder of a package.
fn about_package(name: &'static str, about: &'static str) -> Command {
    let path = Arg::new("path")
        .default_value(".")
        .value_parser(value_parser!(PathBuf))
        .help("The folder of the package");
    Command::new(name).about(about).arg(path)
}

fn image_flag() -> Arg {
    Arg::new("image")
        .long("image")
        .action(ArgAction::SetTrue)
        .help("Writes a container image of the executable instead, for each machine that `asterion` can build for")
}

fn init_command() -> Command {
    Command::new("init")
        .about("Makes a new program in this folder, named after it, and keeps its files")
        .arg(library_flag())
        .arg(page_flag())
}

fn new_command() -> Command {
    let name = Arg::new("name")
        .required(true)
        .help("The name of the package and of its folder");
    Command::new("new")
        .about("Makes a new program in a new folder")
        .arg(name)
        .arg(library_flag())
        .arg(page_flag())
        .arg(app_flag())
}

fn app_flag() -> Arg {
    Arg::new("app")
        .long("app")
        .action(ArgAction::SetTrue)
        .conflicts_with_all(["library", "page"])
        .help("Makes a workspace with an API, a page, and the service of the app")
}

fn page_flag() -> Arg {
    Arg::new("page")
        .long("page")
        .action(ArgAction::SetTrue)
        .conflicts_with("library")
        .help("Makes a page for a browser, which `asterion dev` serves")
}

fn audit_command() -> Command {
    about_program("audit", "Lists what each dependency of a program can do").arg(
        Arg::new("tests")
            .long("tests")
            .action(ArgAction::SetTrue)
            .help("Also follows the tests of the package"),
    )
}

fn lsp_command() -> Command {
    Command::new("lsp").about("Starts the language server, which an editor runs and speaks with")
}

fn library_flag() -> Arg {
    Arg::new("library")
        .long("library")
        .action(ArgAction::SetTrue)
        .help("Makes a package for other packages, without `main`")
}

fn program_argument() -> Arg {
    Arg::new("path")
        .default_value(".")
        .value_parser(value_parser!(PathBuf))
        .help("The folder of the program, or a single file")
}

fn program_path(arguments: &ArgMatches) -> &Path {
    let path = arguments.get_one::<PathBuf>("path");
    path.map_or(Path::new("."), PathBuf::as_path)
}

fn version(number: &str, built_from: Option<&str>) -> String {
    let built_from = built_from.filter(|text| !text.is_empty());
    format!("{number} ({})", built_from.unwrap_or("commit not known"))
}

#[cfg(test)]
mod tests {
    use super::version;

    // [ARC-30]
    #[test]
    fn the_version_names_the_commit_and_its_date() {
        assert_eq!(
            version("0.1.0", Some("fce2cbd1a2b3 2026-12-22")),
            "0.1.0 (fce2cbd1a2b3 2026-12-22)"
        );
        assert_eq!(version("0.1.0", None), "0.1.0 (commit not known)");
        assert_eq!(version("0.1.0", Some("")), "0.1.0 (commit not known)");
    }
}
