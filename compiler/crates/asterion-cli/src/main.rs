//! The `asterion` command.

mod explain;

use std::io::{self, Write};
use std::process::ExitCode;

use clap::{Arg, Command};

fn main() -> io::Result<ExitCode> {
    let matches = command().get_matches();
    if let Some(("explain", arguments)) = matches.subcommand() {
        let id = (arguments.get_one::<String>("rule")).map_or("", String::as_str);
        return explain::run(id, &mut io::stdout().lock(), &mut io::stderr().lock());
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
}
