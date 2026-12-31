//! Runs the programs in `tests/conformance/`, which are named after the rules that they check.
//!
//! One test runs the files of one folder as one package, and the large folders are cut in parts, so
//! that no test comes near the time limit of the test runner. A file that imports another file of
//! `tests/conformance` brings it along into its package. Other tests compile all files of each
//! folder together without running them, to find names that clash and warnings.

use std::fs;
use std::path::{Path, PathBuf};

use crate::program;

use super::parts::{self, root, with_imports};

/// The folders of `tests/conformance`, with the number of parts that each is cut in.
const FOLDERS: &[(&str, usize)] = &[
    ("effects", 2),
    ("expressions", 2),
    ("ffi", 1),
    ("modes", 1),
    ("modules", 1),
    (NATIVE, 3),
    ("opaque_types", 1),
    ("programs", 2),
    ("same_names", 1),
    ("traits", 1),
    ("types", 3),
];

/// What the files of a folder run on: those that call JavaScript in the browser (PKG-03), and all
/// others natively. `native.rs` compares the two targets.
fn target(folder: &str) -> &'static str {
    if folder == FOREIGN {
        "browser"
    } else {
        "native"
    }
}

/// The folder whose files call JavaScript.
const FOREIGN: &str = "ffi";

/// The folder of the files that use what the browser does not have, such as files and `std/crypto`.
/// `native.rs` checks that the compiler refuses them there.
const NATIVE: &str = "native";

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

/// The files of `folder`, of which every `of`th one from `index` on is in the part.
fn part(folder: &str, index: usize, of: usize) -> Vec<String> {
    names_in(folder)
        .into_iter()
        .skip(index)
        .step_by(of)
        .collect()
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

/// What stands on the standard error besides the lines that say after 10 seconds that a test still runs
/// (MOD-23). They depend on how busy the machine is, and the test passes or fails all the same.
fn without_waiting(errors: &str) -> String {
    let is_waiting = |line: &str| {
        let time = line
            .trim_end()
            .strip_suffix("s)")
            .and_then(|line| line.rsplit_once(" ("));
        line.starts_with("still running: ")
            && time.is_some_and(|(_, seconds)| seconds.parse::<u32>().is_ok())
    };
    errors
        .split_inclusive('\n')
        .filter(|line| !is_waiting(line))
        .collect()
}

#[test]
fn only_lines_about_a_test_that_still_runs_are_left_out() {
    let errors =
        "still running: native/a: many rows (10s)\nwarning: something\nstill running: no time\n";
    assert_eq!(
        without_waiting(errors),
        "warning: something\nstill running: no time\n"
    );
}

/// Runs the files of the part as one package on its target, and compares what they print with what
/// they say.
fn programs_say(folder: &str, index: usize, of: usize) {
    let names = with_imports(&part(folder, index, of));
    let package =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rules-{folder}-{index}"));
    let mut lines = Vec::new();
    for name in &names {
        let file = parts::file_of(name).unwrap();
        let text = fs::read_to_string(root().join(file)).unwrap();
        lines.extend(expected(name, &text));
    }
    parts::copy_package(&package, &names);
    let passed = lines.iter().filter(|line| line.starts_with("ok ")).count();
    let count = lines.iter().filter(|line| !line.starts_with(' ')).count();
    lines.push(format!("{passed} of {count} tests passed"));

    let output = program::asterion(&[
        "test",
        "--target",
        target(folder),
        package.to_str().unwrap(),
    ]);
    assert_eq!(
        without_waiting(&String::from_utf8(output.stderr).unwrap()),
        ""
    );
    let printed = program::without_times(&String::from_utf8(output.stdout).unwrap());
    assert_eq!(printed.lines().collect::<Vec<_>>(), lines);
}

#[test]
fn every_conformance_file_is_run() {
    let mut run = Vec::new();
    for &(folder, parts) in FOLDERS {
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

/// Compiles all files of `folder` as one package with `asterion audit`, which checks them without
/// running them, and asserts that none has an error or warning.
fn compile_together(folder: &str) {
    let names = with_imports(&names_in(folder));
    let package =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("compile-together-{folder}"));
    parts::copy_package(&package, &names);
    if folder == FOREIGN {
        let manifest = "[package]\nname = \"foreign\"\ntargets = [\"browser\"]\n";
        fs::write(package.join("asterion.toml"), manifest).unwrap();
    }
    let output = program::asterion(&["audit", package.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(errors, "");
    assert_eq!(output.status.code(), Some(0), "{errors}");
}

#[test]
fn conformance_files_of_effects_compile_together() {
    compile_together("effects");
}

#[test]
fn conformance_files_of_expressions_compile_together() {
    compile_together("expressions");
}

#[test]
fn conformance_files_of_ffi_compile_together() {
    compile_together("ffi");
}

#[test]
fn conformance_files_of_modes_compile_together() {
    compile_together("modes");
}

#[test]
fn conformance_files_of_modules_compile_together() {
    compile_together("modules");
}

#[test]
fn conformance_files_of_native_compile_together() {
    compile_together(NATIVE);
}

#[test]
fn conformance_files_of_opaque_types_compile_together() {
    compile_together("opaque_types");
}

#[test]
fn conformance_files_of_programs_compile_together() {
    compile_together("programs");
}

#[test]
fn conformance_files_of_same_names_compile_together() {
    compile_together("same_names");
}

#[test]
fn conformance_files_of_traits_compile_together() {
    compile_together("traits");
}

#[test]
fn conformance_files_of_types_compile_together() {
    compile_together("types");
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
fn native_1_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 0, 24);
}

#[test]
fn native_2_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 1, 24);
}

#[test]
fn native_3_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 2, 24);
}

#[test]
fn native_4_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 3, 24);
}

#[test]
fn native_5_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 4, 24);
}

#[test]
fn native_6_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 5, 24);
}

#[test]
fn native_7_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 6, 24);
}

#[test]
fn native_8_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 7, 24);
}

#[test]
fn native_9_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 8, 24);
}

#[test]
fn native_10_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 9, 24);
}

#[test]
fn native_11_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 10, 24);
}

#[test]
fn native_12_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 11, 24);
}

#[test]
fn native_13_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 12, 24);
}

#[test]
fn native_14_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 13, 24);
}

#[test]
fn native_15_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 14, 24);
}

#[test]
fn native_16_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 15, 24);
}

#[test]
fn native_17_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 16, 24);
}

#[test]
fn native_18_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 17, 24);
}

#[test]
fn native_19_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 18, 24);
}

#[test]
fn native_20_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 19, 24);
}

#[test]
fn native_21_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 20, 24);
}

#[test]
fn native_22_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 21, 24);
}

#[test]
fn native_23_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 22, 24);
}

#[test]
fn native_24_of_24_do_what_the_rules_say() {
    programs_say(NATIVE, 23, 24);
}

#[test]
fn opaque_types_do_what_the_rules_say() {
    programs_say("opaque_types", 0, 1);
}

#[test]
fn programs_1_of_8_do_what_the_rules_say() {
    programs_say("programs", 0, 8);
}

#[test]
fn programs_2_of_8_do_what_the_rules_say() {
    programs_say("programs", 1, 8);
}

#[test]
fn programs_3_of_8_do_what_the_rules_say() {
    programs_say("programs", 2, 8);
}

#[test]
fn programs_4_of_8_do_what_the_rules_say() {
    programs_say("programs", 3, 8);
}

#[test]
fn programs_5_of_8_do_what_the_rules_say() {
    programs_say("programs", 4, 8);
}

#[test]
fn programs_6_of_8_do_what_the_rules_say() {
    programs_say("programs", 5, 8);
}

#[test]
fn programs_7_of_8_do_what_the_rules_say() {
    programs_say("programs", 6, 8);
}

#[test]
fn programs_8_of_8_do_what_the_rules_say() {
    programs_say("programs", 7, 8);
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

/// What a test says that needs a server of Postgres and has none. `services/postgres` runs these with one.
const NO_SERVER: &str = ": the test has no database: `postgres.in_test` needs a server";

/// Runs the tests of every sixteenth example, from the one at `index` in the sorted list.
fn examples_pass(index: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples");
    let mut folders: Vec<_> = fs::read_dir(root).unwrap().map(Result::unwrap).collect();
    folders.sort_by_key(fs::DirEntry::file_name);
    assert!(!folders.is_empty());
    for folder in folders.iter().skip(index).step_by(16) {
        let output = program::asterion(&["test", folder.path().to_str().unwrap()]);
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        // A folder of several packages names each package before its results.
        let results = String::from_utf8(output.stdout).unwrap();
        let without_server = results.lines().any(|line| line.contains(NO_SERVER));
        let code = i32::from(without_server);
        assert_eq!(output.status.code(), Some(code), "{:?}", folder.path());
        assert!(
            results.lines().any(|line| line.starts_with("ok ")),
            "{results}"
        );
        assert!(
            !results
                .lines()
                .any(|line| line.starts_with("failed ") && !line.contains(NO_SERVER)),
            "{results}"
        );
    }
}

#[test]
fn examples_1_of_16_pass_their_tests() {
    examples_pass(0);
}

#[test]
fn examples_2_of_16_pass_their_tests() {
    examples_pass(1);
}

#[test]
fn examples_3_of_16_pass_their_tests() {
    examples_pass(2);
}

#[test]
fn examples_4_of_16_pass_their_tests() {
    examples_pass(3);
}

#[test]
fn examples_5_of_16_pass_their_tests() {
    examples_pass(4);
}

#[test]
fn examples_6_of_16_pass_their_tests() {
    examples_pass(5);
}

#[test]
fn examples_7_of_16_pass_their_tests() {
    examples_pass(6);
}

#[test]
fn examples_8_of_16_pass_their_tests() {
    examples_pass(7);
}

#[test]
fn examples_9_of_16_pass_their_tests() {
    examples_pass(8);
}

#[test]
fn examples_10_of_16_pass_their_tests() {
    examples_pass(9);
}

#[test]
fn examples_11_of_16_pass_their_tests() {
    examples_pass(10);
}

#[test]
fn examples_12_of_16_pass_their_tests() {
    examples_pass(11);
}

#[test]
fn examples_13_of_16_pass_their_tests() {
    examples_pass(12);
}

#[test]
fn examples_14_of_16_pass_their_tests() {
    examples_pass(13);
}

#[test]
fn examples_15_of_16_pass_their_tests() {
    examples_pass(14);
}

#[test]
fn examples_16_of_16_pass_their_tests() {
    examples_pass(15);
}
