//! `asterion completions`: what makes the Tab key of a shell know the commands and their options
//! (CMD-07).

use std::io::{self, Write};
use std::process::ExitCode;

use clap::builder::PossibleValuesParser;
use clap::{Arg, ArgMatches, Command};
use clap_complete::Shell;

use crate::command_line;

/// The names that `asterion` has.
const NAMES: [&str; 2] = ["asterion", "ast"];

/// The shells, by the names that people call them.
const SHELLS: [(&str, Shell); 3] = [
    ("bash", Shell::Bash),
    ("zsh", Shell::Zsh),
    ("fish", Shell::Fish),
];

/// What `asterion completions` accepts.
pub(crate) fn command() -> Command {
    Command::new("completions")
        .about(
            "Prints the commands for a shell that complete `asterion` and `ast` with the Tab key",
        )
        .arg(
            Arg::new("shell")
                .required(true)
                .value_parser(PossibleValuesParser::new(SHELLS.map(|(name, _)| name)))
                .help("The shell that reads them"),
        )
        .after_help(
            "Put this at the end of the file that the shell reads when it starts:\n  \
             ~/.bashrc                   eval \"$(asterion completions bash)\"\n  \
             ~/.zshrc                    eval \"$(asterion completions zsh)\"\n  \
             ~/.config/fish/config.fish  asterion completions fish | source",
        )
}

/// Prints the commands for the shell that the arguments name.
pub(crate) fn run(arguments: &ArgMatches, out: &mut impl Write) -> io::Result<ExitCode> {
    let name = arguments.get_one::<String>("shell");
    let mut shells = SHELLS.into_iter();
    if let Some((_, shell)) = shells.find(|(shell, _)| name.is_some_and(|name| name == shell)) {
        for name in NAMES {
            out.write_all(&script(shell, name))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The commands that complete a program called `name`.
fn script(shell: Shell, name: &'static str) -> Vec<u8> {
    let mut script = Vec::new();
    let mut command = command_line::commands().name(name).bin_name(name);
    clap_complete::generate(shell, &mut command, name, &mut script);
    script
}
