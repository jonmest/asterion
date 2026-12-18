//! Runs the programs in `tests/conformance/`, which are named after the rules that they check.

use std::fs;
use std::path::{Path, PathBuf};

use crate::program;

/// The files in the folders of `root`, with the paths of their modules.
fn modules(root: &Path) -> Vec<(String, PathBuf)> {
    let mut modules = Vec::new();
    for folder in fs::read_dir(root).unwrap() {
        let folder = folder.unwrap();
        for file in fs::read_dir(folder.path()).unwrap() {
            let path = file.unwrap().path();
            let folder = folder.file_name().into_string().unwrap();
            let name = path.file_stem().unwrap().to_str().unwrap();
            modules.push((format!("{folder}/{name}"), path));
        }
    }
    modules.sort();
    modules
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

#[test]
fn programs_do_what_the_rules_say() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/conformance");
    let mut lines = Vec::new();
    for (module, path) in modules(&root) {
        lines.extend(expected(&module, &fs::read_to_string(path).unwrap()));
    }
    let passed = lines.iter().filter(|line| line.starts_with("ok ")).count();
    let count = lines.iter().filter(|line| !line.starts_with(' ')).count();
    lines.push(format!("{passed} of {count} tests passed"));

    let output = program::asterion(&["test", root.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    let printed = String::from_utf8(output.stdout).unwrap();
    assert_eq!(printed.lines().collect::<Vec<_>>(), lines);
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
