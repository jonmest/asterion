//! Checks that files copied from another project are still what they were (decision 0067).

use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use crate::Result;
use crate::files::Repository;

/// The folders with such files. Each has a list of them with their digests, as `sha256sum` writes it.
const CODE: [&str; 2] = [
    "compiler/runtime/crates/asterion-runtime-memory/llvm-libc",
    "compiler/runtime/crates/asterion-runtime-mlkem/mlkem-native",
];

/// The folder with the public test suites. Each folder in it that has such a list is a copy.
const SUITES: &str = "tests/suites";

const LIST: &str = "SHA256SUMS";

/// The digests of files, by their names.
type Digests = BTreeMap<String, String>;

/// Reports copied files that were changed, added, or removed.
pub(crate) fn check(repository: &Repository) -> Result<Vec<String>> {
    let mut problems = Vec::new();
    let suites = repository.all_files(SUITES)?.into_iter();
    let suites = suites.filter_map(|file| {
        let folder = file.name.strip_suffix(LIST)?.strip_suffix('/')?;
        Some(format!("{SUITES}/{folder}"))
    });
    for folder in suites.chain(CODE.map(str::to_owned)) {
        let listed = listed(&repository.read(&format!("{folder}/{LIST}"))?)?;
        let files = repository.all_files(&folder)?.into_iter();
        let mut found: Digests = files.map(|file| (file.name, digest(&file.bytes))).collect();
        found.remove(LIST);
        problems.extend(differences(&folder, &listed, &found));
    }
    Ok(problems)
}

/// The digests in a list, by the names of the files.
fn listed(list: &str) -> Result<Digests> {
    let lines = list.lines().filter(|line| !line.starts_with('#'));
    lines
        .map(|line| {
            let (digest, name) = line
                .split_once("  ")
                .ok_or_else(|| format!("{LIST}: `{line}` is not a digest and a name"))?;
            Ok((name.to_owned(), digest.to_owned()))
        })
        .collect()
}

fn digest(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let digits: Vec<String> = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    digits.concat()
}

fn differences(folder: &str, listed: &Digests, found: &Digests) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, digest) in listed {
        match found.get(name) {
            None => problems.push(format!("{folder}/{name}: is in {LIST} and missing")),
            Some(other) if other != digest => problems.push(format!(
                "{folder}/{name}: is a copy that nobody may change, and differs from {LIST}"
            )),
            Some(_) => {}
        }
    }
    for name in found.keys() {
        if !listed.contains_key(name) {
            problems.push(format!("{folder}/{name}: is not in {LIST}"));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::{differences, digest, listed};

    #[test]
    fn changed_added_and_removed_files_are_found() {
        let same = digest(b"abc");
        assert!(same.ends_with("f20015ad") && same.len() == 64);
        let list = |names: [&str; 3]| {
            let lines = names.map(|name| format!("{same}  {name}\n"));
            listed(&format!("# from somewhere\n{}", lines.concat())).unwrap()
        };
        let before = list(["a", "b/c", "d"]);
        assert!(differences("x", &before, &before).is_empty());
        let mut after = list(["a", "b/c", "e"]);
        after.insert("a".to_owned(), digest(b"changed"));
        let problems = differences("x", &before, &after);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(listed("no digest").is_err());
    }
}
