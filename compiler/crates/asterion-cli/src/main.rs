//! The `asterion` command.

mod audit;
mod build;
#[expect(
    clippy::disallowed_methods,
    reason = "only this module reads and writes files"
)]
mod disk;
mod explain;
mod fmt;
mod packages;
mod program;
mod publish;
mod run;
mod test;
mod text;

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};

use crate::packages::update;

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
    if let Some(("audit", arguments)) = matches.subcommand() {
        let (out, err) = (&mut io::stdout().lock(), &mut io::stderr().lock());
        return audit::run(program_path(arguments), out, err);
    }
    if let Some(("build", arguments)) = matches.subcommand() {
        return build::run(program_path(arguments), &mut io::stderr().lock());
    }
    if let Some(("run", arguments)) = matches.subcommand() {
        let passed = arguments.get_many::<String>("arguments");
        let passed: Vec<String> = passed.into_iter().flatten().cloned().collect();
        return run::run(program_path(arguments), &passed, &mut io::stderr().lock());
    }
    if let Some(("publish", arguments)) = matches.subcommand() {
        let earlier = arguments.get_one::<PathBuf>("against");
        let err = &mut io::stderr().lock();
        return match earlier.filter(|_| arguments.get_flag("check")) {
            Some(earlier) => publish::check(
                program_path(arguments),
                earlier,
                &mut io::stdout().lock(),
                err,
            ),
            None => publish::not_yet(err),
        };
    }
    if let Some(("test", arguments)) = matches.subcommand() {
        return test::run(program_path(arguments), &mut io::stderr().lock());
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

fn command() -> Command {
    Command::new("asterion")
        .version(env!("CARGO_PKG_VERSION"))
        .about("The Asterion compiler and tools")
        .arg_required_else_help(true)
        .subcommand(about_program(
            "audit",
            "Lists what each dependency of a program can do",
        ))
        .subcommand(about_program(
            "build",
            "Writes a program as JavaScript that a page can load, into `dist`",
        ))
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
        .subcommand(publish_command())
        .subcommand(
            Command::new("run")
                .about("Runs a program")
                .arg(program_argument())
                .arg(
                    Arg::new("arguments")
                        .num_args(0..)
                        .trailing_var_arg(true)
                        .allow_hyphen_values(true)
                        .help("What the program gets as its arguments"),
                ),
        )
        .subcommand(about_program("test", "Runs the tests of a program"))
        .subcommand(update_command())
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
