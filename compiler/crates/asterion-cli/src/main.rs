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

use asterion_compile::Library;
use asterion_lsp::Ending;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};

use crate::packages::new::{self, Kind};
use crate::packages::{editor, update, workspace};
use crate::run::Replace;

fn main() -> io::Result<ExitCode> {
    let matches = command().get_matches();
    if let Some(("explain", arguments)) = matches.subcommand() {
        let id = (arguments.get_one::<String>("rule")).map_or("", String::as_str);
        return explain::run(id, &mut io::stdout().lock(), &mut io::stderr().lock());
    }
    if let Some(("fmt", arguments)) = matches.subcommand() {
        let paths = arguments.get_many::<PathBuf>("paths").into_iter().flatten();
        let mode = if arguments.get_flag("check") {
            fmt::Mode::Check
        } else {
            fmt::Mode::Write
        };
        return fmt::run(paths, mode, &mut io::stderr().lock());
    }
    if let Some(code) = start(&matches)? {
        return Ok(code);
    }
    if let Some(("audit", arguments)) = matches.subcommand() {
        let out = &mut io::stdout().lock();
        return each(
            program_path(arguments),
            Heading::Output,
            |path, std, _, err| audit::run(path, audit::files(arguments), std, out, err),
        );
    }
    if let Some(("dev", arguments)) = matches.subcommand() {
        return dev(arguments);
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
        return publish(arguments);
    }
    if let Some(("api", arguments)) = matches.subcommand() {
        return api(arguments);
    }
    if let Some(("test", arguments)) = matches.subcommand() {
        return test_program(arguments);
    }
    if let Some(("update", arguments)) = matches.subcommand() {
        let accepted = arguments.get_many::<String>("accept");
        let accepted: Vec<String> = accepted.into_iter().flatten().cloned().collect();
        let (out, err) = (&mut io::stdout().lock(), &mut io::stderr().lock());
        return update::run(program_path(arguments), &accepted, out, err);
    }
    write!(io::stderr().lock(), "{}", command().render_help())?;
    Ok(ExitCode::from(2))
}

/// Runs `asterion build`, for the target that the arguments choose.
fn build_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let target = target(arguments);
    each(
        program_path(arguments),
        Heading::Errors,
        |path, std, _, err| match target {
            Target::JavaScript => build::run(path, std, err),
            Target::Native => build::native::build(path, std, err),
        },
    )
}

/// Runs `asterion run`, on the target that the arguments choose.
fn run_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let passed = arguments.get_many::<String>("arguments");
    let passed: Vec<String> = passed.into_iter().flatten().cloned().collect();
    let (path, err) = (program_path(arguments), &mut io::stderr().lock());
    match target(arguments) {
        Target::JavaScript => run::run(path, &passed, err),
        Target::Native => build::native::run(path, &passed, err),
    }
}

/// Runs `asterion test`, on the target that the arguments choose.
fn test_program(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let path = program_path(arguments);
    match target(arguments) {
        Target::JavaScript => each(path, Heading::Output, test::run),
        Target::Native => each(path, Heading::Output, |path, std, _, err| {
            build::native::test(path, std, err)
        }),
    }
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
    let (out, err) = (&mut io::stdout().lock(), &mut io::stderr().lock());
    match matches.subcommand() {
        Some(("new", arguments)) => {
            let name = (arguments.get_one::<String>("name")).map_or("", String::as_str);
            new::new(name, kind(arguments), out, err).map(Some)
        }
        Some(("init", arguments)) => new::init(kind(arguments), out, err).map(Some),
        _ => Ok(None),
    }
}

/// Runs `asterion publish`, which can only compare versions so far.
fn publish(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let earlier = arguments.get_one::<PathBuf>("against");
    let err = &mut io::stderr().lock();
    match earlier.filter(|_| arguments.get_flag("check")) {
        Some(earlier) => changes::publish::check(
            program_path(arguments),
            earlier,
            &mut io::stdout().lock(),
            err,
        ),
        None => changes::publish::not_yet(err),
    }
}

/// Runs `asterion api describe`, `check`, or `accept` (PRG-25, PRG-26).
fn api(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let (out, err) = (&mut io::stdout().lock(), &mut io::stderr().lock());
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
    let (out, err) = (&mut io::stdout().lock(), &mut io::stderr().lock());
    build::dev::run(program_path(arguments), &options, out, err)
}

/// Runs `asterion lsp`: the language server, which speaks with an editor over the standard input
/// and output until the editor ends it (PKG-24).
fn lsp() -> io::Result<ExitCode> {
    let library = Library::new();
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
    mut run: impl FnMut(&Path, &Library, Replace, &mut StderrLock<'static>) -> io::Result<ExitCode>,
) -> io::Result<ExitCode> {
    let err = &mut io::stderr().lock();
    let programs = match workspace::programs(path) {
        Ok(programs) => programs,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    };
    let is_workspace = programs.first().is_some_and(|program| program != path);
    // The programs of a workspace share the standard library.
    let library = Library::new();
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
                let mut out = io::stdout().lock();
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
        .version(env!("CARGO_PKG_VERSION"))
        .about("The Asterion compiler and tools")
        .arg_required_else_help(true)
        .arg(color_argument())
        .subcommand(api_command())
        .subcommand(audit_command())
        .subcommand(
            about_program(
                "build",
                "Writes a program as JavaScript that a page can load, or as an executable, into `dist`",
            )
            .arg(target_argument()),
        )
        .subcommand(dev_command())
        .subcommand(
            Command::new("explain")
                .about("Shows a rule of the language, such as MODE-41")
                .arg(
                    Arg::new("rule")
                        .required(true)
                        .help("The ID from an error message"),
                ),
        )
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
        .subcommand(lsp_command())
        .subcommand(new_command())
        .subcommand(publish_command())
        .subcommand(
            Command::new("run")
                .about("Runs a program")
                .arg(program_argument())
                .arg(target_argument())
                .arg(
                    Arg::new("arguments")
                        .num_args(0..)
                        .trailing_var_arg(true)
                        .allow_hyphen_values(true)
                        .help("What the program gets as its arguments"),
                ),
        )
        .subcommand(about_program("test", "Runs the tests of a program").arg(target_argument()))
        .subcommand(update_command())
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

fn update_command() -> Command {
    let about = "Writes `asterion.lock` anew from the `asterion.toml` files";
    about_program("update", about).arg(
        Arg::new("accept")
            .long("accept")
            .action(ArgAction::Append)
            .help("A package that may change more than its version says"),
    )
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

fn publish_command() -> Command {
    Command::new("publish")
        .about("Says which number of the version a change to a package needs")
        .arg(program_argument())
        .arg(
            Arg::new("check")
                .long("check")
                .action(ArgAction::SetTrue)
                .help("Only reports, and publishes nothing"),
        )
        .arg(
            Arg::new("against")
                .long("against")
                .value_parser(value_parser!(PathBuf))
                .help("A folder with an earlier state of the package"),
        )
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

fn dev_command() -> Command {
    Command::new("dev")
        .about("Serves a page, and builds and loads it again after each change")
        .arg(
            Arg::new("path")
                .default_value(".")
                .value_parser(value_parser!(PathBuf))
                .help("The folder of the package"),
        )
        .arg(
            Arg::new("port")
                .long("port")
                .value_parser(value_parser!(u16))
                .help("The port to listen on; otherwise 8080, or the next free one"),
        )
        .arg(
            Arg::new("api")
                .long("api")
                .help("A server, such as http://127.0.0.1:8082, for what no file answers"),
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

/// What a program is compiled to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    /// JavaScript, for Node and browsers.
    JavaScript,
    /// An executable for x86-64 Linux (decision 0027).
    Native,
}

fn target_argument() -> Arg {
    Arg::new("target")
        .long("target")
        .value_parser(["javascript", "native"])
        .default_value("javascript")
        .help("What the program is compiled to: JavaScript, or an executable for x86-64 Linux")
}

fn target(arguments: &ArgMatches) -> Target {
    match arguments.get_one::<String>("target").map(String::as_str) {
        Some("native") => Target::Native,
        Some(_) | None => Target::JavaScript,
    }
}

fn program_path(arguments: &ArgMatches) -> &Path {
    let path = arguments.get_one::<PathBuf>("path");
    path.map_or(Path::new("."), PathBuf::as_path)
}
