//! The `asterion` command.

#[expect(
    clippy::disallowed_methods,
    reason = "files enter through `asterion-db` once it exists (M2); until then, only here"
)]
mod disk;
mod explain;
mod fmt;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Arg, ArgAction, Command, value_parser};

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
    write!(io::stderr().lock(), "{}", command().render_help())?;
    Ok(ExitCode::from(2))
}

fn command() -> Command {
    Command::new("asterion")
        .version(env!("CARGO_PKG_VERSION"))
        .about("The Asterion compiler and tools")
        .arg_required_else_help(true)
        .subcommand(
            Command::new("explain")
                .about("Shows a rule of the language, such as MODE-09")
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
}
