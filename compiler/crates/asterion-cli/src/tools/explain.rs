//! `asterion explain MODE-41`

use std::io::{self, Write};
use std::process::ExitCode;

use asterion_spec::SpecRule;
use clap::{Arg, Command};

/// What `asterion explain` accepts.
pub(crate) fn command() -> Command {
    Command::new("explain")
        .about("Shows a rule of the language, such as MODE-41")
        .arg(
            Arg::new("rule")
                .required(true)
                .help("The ID from an error message"),
        )
}

/// Prints the rule named `id`, after a wrong and a right program if there are any. Or says that there
/// is no such rule.
pub(crate) fn run(id: &str, out: &mut impl Write, err: &mut impl Write) -> io::Result<ExitCode> {
    let Some(rule) = SpecRule::from_id(id) else {
        writeln!(err, "There is no rule `{id}`. Rules look like `MODE-41`.")?;
        return Ok(ExitCode::FAILURE);
    };
    writeln!(out, "{rule}\n")?;
    if let Some(mistake) = rule.mistake() {
        writeln!(out, "{mistake}\n\nThe rule:")?;
    }
    // The terminal does not show Markdown, and bold markers only get in the way.
    writeln!(out, "{}", rule.text().replace("**", ""))?;
    Ok(ExitCode::SUCCESS)
}
