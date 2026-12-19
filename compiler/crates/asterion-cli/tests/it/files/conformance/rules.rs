//! Runs the programs in `tests/conformance/`, which are named after the rules that they check.
//!
//! One test runs the files of one folder as one package, and the large folders are cut in parts, so
//! that no test comes near the time limit of the test runner. A file that imports another file of
//! `tests/conformance` brings it along into its package.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::program;

/// The folders of `tests/conformance`, with the number of parts that each is cut in.
const FOLDERS: [(&str, usize); 10] = [
    ("effects", 2),
    ("expressions", 2),
    ("ffi", 1),
    ("modes", 1),
    ("modules", 1),
    ("opaque_types", 1),
    ("programs", 2),
    ("same_names", 1),
    ("traits", 1),
    ("types", 3),
];

/// The folder `tests/conformance`.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/conformance")
}

/// The names (`folder/name`) of the files in `folder`, sorted.
fn names_in(folder: &str) -> Vec<String> {
    let mut names = Vec::new();
    for file in fs::read_dir(root().join(folder)).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "ast") {
            continue;
        }
        let name = path.file_stem().unwrap().to_str().unwrap();
        names.push(format!("{folder}/{name}"));
    }
    names.sort();
    names
}

/// The files of `folder` that are not programs, such as the JavaScript that programs import.
fn other_files(folder: &str) -> Vec<PathBuf> {
    let files = fs::read_dir(root().join(folder)).unwrap();
    let paths = files.map(|file| file.unwrap().path());
    paths
        .filter(|path| path.extension().is_none_or(|extension| extension != "ast"))
        .collect()
}

/// The files of `folder`, of which every `of`th one from `index` on is in the part.
fn part(folder: &str, index: usize, of: usize) -> Vec<String> {
    names_in(folder)
        .into_iter()
        .skip(index)
        .step_by(of)
        .collect()
}

/// The names that the file `name` imports and that are files of `tests/conformance`.
fn imports(name: &str) -> Vec<String> {
    let text = fs::read_to_string(root().join(format!("{name}.ast"))).unwrap();
    let imported = text.lines().filter_map(|line| line.strip_prefix("import "));
    let paths = imported.filter_map(|rest| rest.split_whitespace().next());
    let files = paths.filter(|path| root().join(format!("{path}.ast")).is_file());
    files.map(str::to_owned).collect()
}

/// The names in `part` and the files that they import, and those files import, sorted.
fn with_imports(part: &[String]) -> Vec<String> {
    let mut all: BTreeSet<String> = part.iter().cloned().collect();
    let mut open: Vec<String> = part.to_vec();
    while let Some(name) = open.pop() {
        for import in imports(&name) {
            if all.insert(import.clone()) {
                open.push(import);
            }
        }
    }
    all.into_iter().collect()
}

/// What running the tests of a module should print. A test passes unless the lines before it are
/// a comment such as `// panics: division by zero`, maybe followed by lines such as `// |   more`
/// for the lines of the message after the first one.
fn expected(module: &str, text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut message: Option<Vec<String>> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("test \"") {
            let (name, _) = rest.split_once("\" {").unwrap();
            match message.take() {
                Some(message) => {
                    lines.push(format!("failed {module}: {name}: {}", message[0]));
                    lines.extend(message[1..].iter().cloned());
                }
                None => lines.push(format!("ok {module}: {name}")),
            }
        } else if let Some(first) = line.strip_prefix("// panics: ") {
            message = Some(vec![first.to_owned()]);
        } else if let (Some(more), Some(message)) = (line.strip_prefix("// | "), &mut message) {
            message.push(more.to_owned());
        } else {
            message = None;
        }
    }
    lines
}

/// Runs the files of the part as one package, and compares what they print with what they say.
fn programs_say(folder: &str, index: usize, of: usize) {
    let names = with_imports(&part(folder, index, of));
    let package =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rules-{folder}-{index}"));
    drop(fs::remove_dir_all(&package));
    let mut lines = Vec::new();
    for name in &names {
        let text = fs::read_to_string(root().join(format!("{name}.ast"))).unwrap();
        lines.extend(expected(name, &text));
        let copy = package.join(format!("{name}.ast"));
        fs::create_dir_all(copy.parent().unwrap()).unwrap();
        fs::write(copy, text).unwrap();
    }
    for folder in names
        .iter()
        .filter_map(|name| name.split_once('/'))
        .map(|(folder, _)| folder)
    {
        for other in other_files(folder) {
            let copy = package.join(folder).join(other.file_name().unwrap());
            fs::write(copy, fs::read(other).unwrap()).unwrap();
        }
    }
    let passed = lines.iter().filter(|line| line.starts_with("ok ")).count();
    let count = lines.iter().filter(|line| !line.starts_with(' ')).count();
    lines.push(format!("{passed} of {count} tests passed"));

    let output = program::asterion(&["test", package.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let printed = String::from_utf8(output.stdout).unwrap();
    assert_eq!(printed.lines().collect::<Vec<_>>(), lines);
}

#[test]
fn every_conformance_file_is_run() {
    let mut run = Vec::new();
    for (folder, parts) in FOLDERS {
        for index in 0..parts {
            run.extend(part(folder, index, parts));
        }
    }
    let mut on_disk = Vec::new();
    for folder in fs::read_dir(root()).unwrap() {
        let folder = folder.unwrap().file_name().into_string().unwrap();
        assert!(
            FOLDERS.iter().any(|(known, _)| *known == folder),
            "{folder} is in no test: add a test for the folder"
        );
        on_disk.extend(names_in(&folder));
    }
    run.sort();
    on_disk.sort();
    assert_eq!(run, on_disk, "a file is in no part, or in two");
}

#[test]
fn effects_1_of_2_do_what_the_rules_say() {
    programs_say("effects", 0, 2);
}

#[test]
fn effects_2_of_2_do_what_the_rules_say() {
    programs_say("effects", 1, 2);
}

#[test]
fn expressions_1_of_2_do_what_the_rules_say() {
    programs_say("expressions", 0, 2);
}

#[test]
fn expressions_2_of_2_do_what_the_rules_say() {
    programs_say("expressions", 1, 2);
}

#[test]
fn ffi_do_what_the_rules_say() {
    programs_say("ffi", 0, 1);
}

#[test]
fn modes_do_what_the_rules_say() {
    programs_say("modes", 0, 1);
}

#[test]
fn modules_do_what_the_rules_say() {
    programs_say("modules", 0, 1);
}

#[test]
fn opaque_types_do_what_the_rules_say() {
    programs_say("opaque_types", 0, 1);
}

#[test]
fn programs_1_of_2_do_what_the_rules_say() {
    programs_say("programs", 0, 2);
}

#[test]
fn programs_2_of_2_do_what_the_rules_say() {
    programs_say("programs", 1, 2);
}

#[test]
fn same_names_do_what_the_rules_say() {
    programs_say("same_names", 0, 1);
}

#[test]
fn traits_do_what_the_rules_say() {
    programs_say("traits", 0, 1);
}

#[test]
fn types_1_of_3_do_what_the_rules_say() {
    programs_say("types", 0, 3);
}

#[test]
fn types_2_of_3_do_what_the_rules_say() {
    programs_say("types", 1, 3);
}

#[test]
fn types_3_of_3_do_what_the_rules_say() {
    programs_say("types", 2, 3);
}

#[test]
fn examples_pass_their_tests() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let mut folders: Vec<_> = fs::read_dir(root).unwrap().map(Result::unwrap).collect();
    folders.sort_by_key(fs::DirEntry::file_name);
    assert!(!folders.is_empty());
    for folder in folders {
        let output = program::asterion(&["test", folder.path().to_str().unwrap()]);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        assert_eq!(output.status.code(), Some(0), "{:?}", folder.path());
    }
}
