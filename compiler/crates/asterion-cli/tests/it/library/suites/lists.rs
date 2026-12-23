//! The lists beside a suite: `fails.txt`, the cases that fail today, and `refused.txt`, those that
//! the library refuses on purpose. A line is the name of a case, ` -- `, and why.

use std::collections::BTreeMap;
use std::fs;

use crate::files::folder;

use super::upstream;

/// Between the name of a case and the reason.
const BETWEEN: &str = " -- ";

/// The first lines of `fails.txt`.
const FAILS_HEAD: &str =
    "# The cases that fail today, and what comes out. A case that passes has to leave this list.
# Nobody adds a line without the approval of a person (WFL-10): `compiler/ratchet.toml` counts them.
";

/// Cases with their reasons.
pub(crate) type Listed = BTreeMap<String, String>;

/// Reads a list of a format. A list that does not exist is empty.
pub(crate) fn read(suite: &str, list: &str) -> Listed {
    let path = format!("{suite}/{list}");
    if !upstream::root().join(&path).exists() {
        return Listed::new();
    }
    let text = upstream::text(&path);
    let lines = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    lines
        .map(|line| {
            let (name, reason) = line
                .split_once(BETWEEN)
                .unwrap_or_else(|| panic!("{path}: `{line}` has no reason"));
            (name.to_owned(), reason.to_owned())
        })
        .collect()
}

/// Writes `fails.txt` of a format, or removes it if nothing fails.
pub(crate) fn write_fails(suite: &str, fails: &Listed) {
    let path = upstream::root().join(suite).join("fails.txt");
    if fails.is_empty() {
        drop(fs::remove_file(path));
        return;
    }
    let lines = fails
        .iter()
        .map(|(name, reason)| format!("{name}{BETWEEN}{reason}\n"));
    let lines: String = lines.collect();
    folder::write(&path, &format!("{FAILS_HEAD}{lines}"));
}

/// Whether a name fits a pattern, in which `*` stands for any text.
pub(crate) fn fits(pattern: &str, name: &str) -> bool {
    let Some((start, rest)) = pattern.split_once('*') else {
        return pattern == name;
    };
    name.strip_prefix(start).is_some_and(|name| {
        let mut ends = name.char_indices().map(|(at, _)| at).chain([name.len()]);
        ends.any(|at| name.get(at..).is_some_and(|name| fits(rest, name)))
    })
}

#[test]
fn a_star_stands_for_any_text() {
    assert!(fits("f64 * .*", "f64 a:1 .5") && fits("a*", "a") && fits("a", "a"));
    assert!(!fits("f64 * .*", "f64 a:1 0.5") && !fits("a", "ab") && !fits("*b", "ba"));
}
