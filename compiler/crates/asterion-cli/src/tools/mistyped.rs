//! What is said about a command or an option that does not exist (CMD-09): in the words of the
//! compiler and of `std/system/args`, with the name that was meant, if one is close.

use std::ffi::OsString;
use std::fmt::{self, Display, Formatter};

use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Arg, Command, Error};

use crate::command_line::PASSED;

/// Commands of the tools of other languages, and what does their work here.
const ELSEWHERE: [(&str, &str); 6] = [
    (
        "add",
        "a dependency is a line under `[dependencies]` in `asterion.toml`, such as `json = { path = \
         \"../json\" }` (PKG-13)",
    ),
    (
        "clean",
        "a build writes only into the folder `dist`: delete that folder",
    ),
    ("format", "`asterion fmt` formats code"),
    ("init", "`asterion new .` makes a package in this folder"),
    ("lint", "`asterion check` shows errors and warnings"),
    (
        "repl",
        "`asterion run -` runs lines that you type, and Ctrl-D ends them",
    ),
];

/// A command or an option that does not exist.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Mistyped {
    /// The command that it was given to, such as `asterion test`.
    command: String,
    what: What,
    written: String,
    /// What was meant, if something is close.
    similar: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Command,
    Option,
    /// An option of a command that passes some on to a program.
    OptionOfProgram,
}

impl Mistyped {
    /// What `error` is about, if it is about such a name in `words`.
    pub(crate) fn of(error: &Error, words: &[OsString], root: Command) -> Option<Self> {
        let is_option = error.kind() == ErrorKind::UnknownArgument;
        let kind = if is_option {
            ContextKind::InvalidArg
        } else if error.kind() == ErrorKind::InvalidSubcommand {
            ContextKind::InvalidSubcommand
        } else {
            return None;
        };
        let Some(ContextValue::String(written)) = error.get(kind) else {
            return None;
        };
        if is_option && !written.starts_with('-') {
            return None;
        }
        let (command, name) = innermost(root, words);
        let (what, names) = if is_option {
            let passes_on = command
                .get_arguments()
                .any(|argument| argument.get_id() == PASSED);
            let what = if passes_on {
                What::OptionOfProgram
            } else {
                What::Option
            };
            (what, options(&command))
        } else {
            let commands = command.get_subcommands().filter(|one| !one.is_hide_set());
            let names = commands.map(|one| one.get_name().to_owned());
            (What::Command, names.collect())
        };
        Some(Self {
            command: name,
            what,
            similar: asterion_compile::similar(written, names.into_iter()),
            written: written.clone(),
        })
    }
}

/// The command that `words` name, such as `asterion api check`, and its name.
fn innermost(root: Command, words: &[OsString]) -> (Command, String) {
    let mut name = root.get_name().to_owned();
    let mut command = root;
    for word in words.iter().skip(1) {
        let Some(next) = command.find_subcommand(word) else {
            continue;
        };
        name = format!("{name} {}", next.get_name());
        command = next.clone();
    }
    (command, name)
}

/// The long names of the options of `command`.
fn options(command: &Command) -> Vec<String> {
    let shown = command.get_arguments().filter(|one| !one.is_hide_set());
    let own = shown.filter_map(Arg::get_long);
    // Every command has these two.
    let names = own.chain(["help", "color"]);
    names.map(|name| format!("--{name}")).collect()
}

impl Display for Mistyped {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Self {
            command,
            what,
            written,
            similar,
        } = self;
        match what {
            What::Command => write!(f, "there is no command `{written}`")?,
            What::Option | What::OptionOfProgram => {
                write!(f, "`{command}` has no option `{written}`")?;
            }
        }
        let elsewhere = ELSEWHERE.iter().find(|(name, _)| name == written);
        let elsewhere = elsewhere.filter(|_| *what == What::Command);
        match (similar, elsewhere) {
            (_, Some((_, here))) => write!(f, ": {here}")?,
            (Some(similar), None) => write!(f, ": did you mean `{similar}`?")?,
            (None, None) if *what == What::OptionOfProgram => {
                write!(
                    f,
                    ": write the arguments of your program after `--`, as in `-- {written}`"
                )?;
            }
            (None, None) => {}
        }
        write!(f, "\n`{command} --help` lists them all")
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::Mistyped;
    use crate::command_line;

    /// What is said about a command line, without the last line.
    fn said(line: &str) -> Option<String> {
        let words: Vec<_> = line.split(' ').map(OsString::from).collect();
        let error = command_line::command().try_get_matches_from(&words).err()?;
        let said = Mistyped::of(&error, &words, command_line::command())?.to_string();
        said.split_once('\n').map(|(first, _)| first.to_owned())
    }

    // [CMD-09]
    #[test]
    fn a_name_that_is_close_is_what_was_meant() {
        for (line, meant) in [
            (
                "asterion tset",
                "there is no command `tset`: did you mean `test`?",
            ),
            (
                "asterion test --onli x",
                "`asterion test` has no option `--onli`: did you mean `--only`?",
            ),
            (
                "asterion api checks",
                "there is no command `checks`: did you mean `check`?",
            ),
            ("asterion deploy", "there is no command `deploy`"),
            (
                "asterion fmt --fast",
                "`asterion fmt` has no option `--fast`",
            ),
            (
                "asterion run --port 80",
                "`asterion run` has no option `--port`: write the arguments of your program after \
                 `--`, as in `-- --port`",
            ),
        ] {
            assert_eq!(said(line).as_deref(), Some(meant));
        }
        assert_eq!(said("asterion test --seed x"), None);
    }

    // [CMD-09]
    #[test]
    fn a_command_of_another_tool_leads_to_what_does_its_work() {
        let init = said("asterion init").unwrap();
        assert!(init.ends_with("`asterion new .` makes a package in this folder"));
        assert!(said("asterion lint").unwrap().contains("asterion check"));
        // None of them is a command here.
        for (name, _) in super::ELSEWHERE {
            assert!(said(&format!("asterion {name}")).is_some(), "{name}");
        }
    }
}
