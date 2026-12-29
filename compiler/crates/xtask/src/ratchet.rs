//! Numbers that may only improve (GRD-15).

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt::Write;

use crate::files::Repository;
use crate::{Result, coverage, exceptions, layers, library};

const RATCHET: &str = "compiler/ratchet.toml";

/// The conformance programs that the native target runs (decision 0029).
const NATIVE: &str = "tests/native.txt";

type Counts = BTreeMap<String, i64>;

/// Reports every number that differs from the stored one.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let stored = parse(&repository.read(RATCHET)?)?;
    Ok(compare(&stored, &measure(repository)?))
}

/// Stores the current numbers, unless one got worse.
pub(crate) fn lower(repository: &Repository) -> Result<()> {
    let old = repository.read(RATCHET)?;
    let stored = parse(&old)?;
    let current = measure(repository)?;
    if let Some((name, count)) =
        (current.iter()).find(|(name, count)| **count > limit(&stored, name))
    {
        let limit = limit(&stored, name);
        return Err(format!(
            "{name} went up from {limit} to {count}, which needs a decision record"
        )
        .into());
    }
    let comment = old.lines().take_while(|line| line.starts_with('#'));
    let mut new = String::new();
    for line in comment {
        writeln!(new, "{line}")?;
    }
    for (name, count) in current {
        writeln!(new, "{name:?} = {count}")?;
    }
    repository.write(RATCHET, &new)
}

/// A number that is not stored has to be zero.
fn limit(stored: &Counts, name: &str) -> i64 {
    stored.get(name).copied().unwrap_or(0)
}

fn measure(repository: &Repository) -> Result<Counts> {
    let mut counts = Counts::new();
    let exceptions = exceptions::find(repository)?.into_iter();
    let suppressed = exceptions.flat_map(|found| found.lints);
    for lint in suppressed {
        *counts.entry(format!("suppressed {lint}")).or_default() += 1;
    }
    let untested = coverage::untested(repository)?.len();
    counts.insert("rules without a test".to_owned(), i64::try_from(untested)?);
    for (name, workspace) in [
        ("third-party packages", "compiler"),
        (
            "third-party packages of the runtime library",
            "compiler/runtime",
        ),
    ] {
        let third_party = layers::third_party(repository, workspace)?.len();
        counts.insert(name.to_owned(), i64::try_from(third_party)?);
    }
    counts.insert(
        "conformance files not on the native target".to_owned(),
        not_native(repository)?,
    );
    counts.insert(
        "failing cases of public test suites".to_owned(),
        failing(repository)?,
    );
    counts.insert(
        "what the library does not do yet".to_owned(),
        i64::try_from(library::count(repository)?)?,
    );
    Ok(counts)
}

/// How many conformance programs the native target does not run: those outside of the folder
/// `native`, which run only there, that are not in the list of those that it runs as JavaScript
/// does. A listed file that does not exist is an error.
fn not_native(repository: &Repository) -> Result<i64> {
    let mut programs = repository.files("tests/conformance", "ast")?;
    programs.retain(|program| !program.path.starts_with("tests/conformance/native/"));
    let listed = repository.read(NATIVE)?;
    let mut passing = 0;
    for line in listed.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let path = format!("tests/conformance/{line}");
        if !programs.iter().any(|program| program.path == path) {
            return Err(format!("{NATIVE}: {line} is not a conformance program").into());
        }
        passing += 1;
    }
    Ok(i64::try_from(programs.len())? - passing)
}

/// How many cases of the suites in `tests/suites` fail: the lines of the lists beside them
/// (decision 0070).
fn failing(repository: &Repository) -> Result<i64> {
    let files = repository.all_files("tests/suites")?.into_iter();
    let lists = files.filter(|file| file.name.ends_with("/fails.txt"));
    let counts = lists.map(|list| {
        let text = String::from_utf8_lossy(&list.bytes);
        text.lines().filter(|line| line.contains(" -- ")).count()
    });
    Ok(i64::try_from(counts.sum::<usize>())?)
}

fn parse(text: &str) -> Result<Counts> {
    let table: toml::Table = text.parse()?;
    table
        .into_iter()
        .map(|(name, count)| match count.as_integer() {
            Some(count) => Ok((name, count)),
            None => Err(format!("{RATCHET}: {name} is not a number").into()),
        })
        .collect()
}

fn compare(stored: &Counts, current: &Counts) -> Vec<String> {
    let names = stored
        .keys()
        .chain(current.keys().filter(|name| !stored.contains_key(*name)));
    names
        .filter_map(|name| {
            let (limit, count) = (limit(stored, name), limit(current, name));
            match count.cmp(&limit) {
                Ordering::Equal => None,
                Ordering::Less => Some(format!(
                    "{name} improved from {limit} to {count}: run `cargo xtask ratchet`"
                )),
                Ordering::Greater => {
                    Some(format!("{name} went up from {limit} to {count} (GRD-15)"))
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{compare, parse};

    #[test]
    fn every_change_is_reported() {
        let stored = parse("same = 1\nbetter = 2\nworse = 1\ngone = 1\n").unwrap();
        let current = parse("same = 1\nbetter = 1\nworse = 2\nnew = 1\n").unwrap();
        assert_eq!(
            compare(&stored, &current),
            [
                "better improved from 2 to 1: run `cargo xtask ratchet`",
                "gone improved from 1 to 0: run `cargo xtask ratchet`",
                "worse went up from 1 to 2 (GRD-15)",
                "new went up from 0 to 1 (GRD-15)",
            ]
        );
    }
}
