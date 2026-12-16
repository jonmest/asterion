//! Lists suppressed lints (GRD-18).

use std::fmt;

use crate::Result;
use crate::files::{Repository, TextFile};

/// One `#[expect(...)]` attribute.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Exception {
    /// The file and line.
    place: String,
    /// The suppressed lints.
    pub(crate) lints: Vec<String>,
    /// Why they are suppressed.
    reason: Option<String>,
}

impl fmt::Display for Exception {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = self.reason.as_deref().unwrap_or("NO REASON GIVEN");
        write!(f, "{}: {}: {reason}", self.place, self.lints.join(", "))
    }
}

/// All suppressed lints in the compiler.
pub(crate) fn find(repository: &Repository) -> Result<Vec<Exception>> {
    Ok(repository.rust_files()?.iter().flat_map(find_in).collect())
}

/// Reports suppressions without a reason. Clippy does the same, but only in code that it compiles.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    Ok(find(repository)?
        .iter()
        .filter(|exception| exception.reason.is_none())
        .map(ToString::to_string)
        .collect())
}

fn find_in(file: &TextFile) -> Vec<Exception> {
    let mut found = Vec::new();
    let mut lines = (1..).zip(file.text.lines());
    while let Some((number, line)) = lines.next() {
        let trimmed = line.trim_start();
        if !trimmed.starts_with("#[expect(") && !trimmed.starts_with("#![expect(") {
            continue;
        }
        let mut attribute = trimmed.to_owned();
        while !attribute.ends_with(")]") {
            let Some((_, next)) = lines.next() else { break };
            attribute.push_str(next.trim());
        }
        found.push(parse(&attribute, format!("{}:{number}", file.path)));
    }
    found
}

fn parse(attribute: &str, place: String) -> Exception {
    let inner = attribute.split_once('(').map_or("", |(_, rest)| rest);
    let inner = inner.trim_end_matches(")]");
    let (lints, reason) = match inner.split_once("reason =") {
        Some((lints, reason)) => (lints, Some(reason.trim().trim_matches('"').to_owned())),
        None => (inner, None),
    };
    let lints = lints
        .split(',')
        .map(str::trim)
        .filter(|lint| !lint.is_empty());
    Exception {
        place,
        lints: lints.map(str::to_owned).collect(),
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::find_in;
    use crate::files::TextFile;

    fn shown(text: &str) -> Vec<String> {
        let file = TextFile {
            path: "a.rs".to_owned(),
            text: text.to_owned(),
        };
        find_in(&file).iter().map(ToString::to_string).collect()
    }

    #[test]
    fn attributes_are_found_on_one_line_and_on_several() {
        assert_eq!(
            shown("#[expect(dead_code, reason = \"later\")]\nfn f() {}\n"),
            ["a.rs:1: dead_code: later"]
        );
        assert_eq!(
            shown("\n#![expect(\n    clippy::a,\n    clippy::b,\n    reason = \"x, y\"\n)]\n"),
            ["a.rs:2: clippy::a, clippy::b: x, y"]
        );
    }

    #[test]
    fn a_missing_reason_is_visible() {
        assert_eq!(
            shown("#[expect(dead_code)]"),
            ["a.rs:1: dead_code: NO REASON GIVEN"]
        );
    }
}
