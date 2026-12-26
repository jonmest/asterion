//! The command line: what `asterion` accepts. Each command that has more than a few arguments says
//! them in its own file.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use clap::parser::ValueSource;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};

use crate::build;
use crate::build::target;
use crate::changes::{commands, proto};
use crate::packages::search::nearest::Place;
use crate::test;
use crate::text;
use crate::tools::mistyped::Mistyped;
use crate::tools::{check, completions, doc, watch};

/// What `asterion --version` says after the name (ARC-30). `build.rs` finds the commit and its date.
static VERSION: LazyLock<String> =
    LazyLock::new(|| version(env!("CARGO_PKG_VERSION"), env!("ASTERION_BUILT_FROM")));

/// The names of the folder of a program and of what it gets, for `clap`.
const PATH: &str = "path";
pub(crate) const PASSED: &str = "arguments";

/// The command line: what `asterion` accepts. `--help` lists the commands in this order: starting,
/// the ones of every day, those for a question, and those for packages that others use.
pub(crate) fn command() -> Command {
    // `asterion dev` does what `run --watch` would. Who tries that is told so.
    commands()
        .mut_subcommand("run", |run| run.arg(watch::flag().hide(true)))
        .subcommand(watch::command())
}

/// The same without what is not for people.
pub(crate) fn commands() -> Command {
    Command::new("asterion")
        .version(VERSION.as_str())
        .about("The Asterion compiler and tools")
        .arg_required_else_help(true)
        .arg(color_argument())
        .subcommand(new_command())
        .subcommand(check::command())
        .subcommand(run_command())
        .subcommand(test::with_arguments(
            about_program("test", "Runs the tests of a program")
                .arg(target::argument())
                .arg(watch::flag()),
        ))
        .subcommand(build::debug::command(program_argument()))
        .subcommand(build::dev::command())
        .subcommand(build_command())
        .subcommand(fmt_command())
        .subcommand(doc::command())
        .subcommand(audit_command())
        .subcommand(commands::update_command())
        .subcommand(commands::publish_command().arg(program_argument()))
        .subcommand(api_command())
        .subcommand(proto::command())
        .subcommand(lsp_command())
        .subcommand(completions::command())
}

fn run_command() -> Command {
    Command::new("run")
        .about("Runs a program, or a few lines from the standard input")
        .arg(program_argument().help(
            "The folder of the program, a single file, or `-` for the lines of the standard input",
        ))
        .arg(target::argument())
        .arg(passed_arguments())
}

/// What a program gets as its arguments: all that comes after its folder.
pub(crate) fn passed_arguments() -> Arg {
    Arg::new(PASSED)
        .num_args(0..)
        .trailing_var_arg(true)
        .allow_hyphen_values(true)
        .help("What the program gets as its arguments, which can also come after `--`")
}

/// The arguments for the program.
pub(crate) fn passed(arguments: &ArgMatches) -> Vec<String> {
    let passed = arguments.get_many::<String>(PASSED);
    passed.into_iter().flatten().cloned().collect()
}

/// What the command line `words` says. What comes after `--` is for the program, also without a
/// folder before it, which is then the current one. `None` after a name that does not exist was
/// shown. For everything else that is wrong, `clap` ends the process.
pub(crate) fn matches(mut words: Vec<OsString>) -> io::Result<Option<ArgMatches>> {
    let end = words.iter().position(|word| word == "--");
    let before = end.and_then(|end| words.get(..end));
    let has_no_folder = before.is_some_and(|before| {
        let matches = command().try_get_matches_from(before);
        matches.is_ok_and(|matches| {
            let arguments = matches.subcommand().map(|(_, arguments)| arguments);
            arguments.is_some_and(|arguments| {
                arguments.try_contains_id(PASSED).is_ok()
                    && arguments.value_source(PATH) == Some(ValueSource::DefaultValue)
            })
        })
    });
    if let Some(end) = end.filter(|_| has_no_folder) {
        words.insert(end, OsString::from("."));
    }
    let error = match command().try_get_matches_from(&words) {
        Ok(matches) => return Ok(Some(matches)),
        Err(error) => error,
    };
    match Mistyped::of(&error, &words, command()) {
        Some(mistyped) => writeln!(text::errors(), "error: {mistyped}").map(|()| None),
        None => without_commands(&words).unwrap_or(error).exit(),
    }
}

/// The error for `words` when each character that a terminal takes for a command is written as in code (ARC-22),
/// because `clap` shows the words as they came.
fn without_commands(words: &[OsString]) -> Option<clap::Error> {
    let shown = words.iter().map(|word| match word.to_str() {
        Some(word) => OsString::from(asterion_render::visible(word).as_ref()),
        None => word.clone(),
    });
    command().try_get_matches_from(shown).err()
}

fn build_command() -> Command {
    let about = "Writes a program into `dist`: an executable, or JavaScript for a page";
    about_program("build", about)
        .arg(target::argument())
        .arg(image_flag())
}

fn fmt_command() -> Command {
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
        )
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

pub(crate) fn api_command() -> Command {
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
    let path = Arg::new(PATH)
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

fn new_command() -> Command {
    let name = Arg::new("name")
        .required(true)
        .help("The name of the package and of its folder, or `.` for a package in this folder");
    Command::new("new")
        .about("Makes a new program in a new folder, or in this one")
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

pub(crate) fn program_argument() -> Arg {
    Arg::new(PATH)
        .default_value(".")
        .value_parser(value_parser!(PathBuf))
        .help("The folder of the program, or a single file")
}

/// The commit is not known outside of a Git repository, as when a copy of the files is built.
fn version(number: &str, built_from: &str) -> String {
    let built_from = match built_from {
        "" => "commit not known",
        known => known,
    };
    format!("{number} ({built_from})")
}

/// What the arguments name: a package or a program, and which of its files (PKG-32).
pub(crate) fn place(arguments: &ArgMatches) -> io::Result<Place> {
    let path = arguments.get_one::<PathBuf>(PATH);
    let path = path.map_or(Path::new("."), PathBuf::as_path);
    Place::around(path).map_err(io::Error::other)
}

/// The package or the program that the arguments name, as a folder or a single file.
pub(crate) fn package_path(arguments: &ArgMatches) -> io::Result<PathBuf> {
    place(arguments).map(|place| place.path)
}

/// The same for a command that starts the program.
pub(crate) fn program_path(arguments: &ArgMatches) -> io::Result<PathBuf> {
    place(arguments)?.program().map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::version;

    // [ARC-30]
    #[test]
    fn the_version_names_the_commit_and_its_date() {
        assert_eq!(
            version("0.1.0", "fce2cbd1a2b3 2026-12-22"),
            "0.1.0 (fce2cbd1a2b3 2026-12-22)"
        );
        assert_eq!(version("0.1.0", ""), "0.1.0 (commit not known)");
    }
}
