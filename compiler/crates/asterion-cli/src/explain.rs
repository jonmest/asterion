//! `asterion explain MODE-41`

use std::io::{self, Write};
use std::process::ExitCode;

use asterion_spec::SpecRule;

/// Prints the rule named `id`, or says that there is none.
pub(crate) fn run(id: &str, out: &mut impl Write, err: &mut impl Write) -> io::Result<ExitCode> {
    let Some(rule) = SpecRule::from_id(id) else {
        writeln!(err, "There is no rule `{id}`. Rules look like `MODE-41`.")?;
        return Ok(ExitCode::FAILURE);
    };
    // The terminal does not show Markdown, and bold markers only get in the way.
    writeln!(out, "{rule}\n\n{}", rule.text().replace("**", ""))?;
    Ok(ExitCode::SUCCESS)
}
