//! Runs the conformance programs on both targets, and checks that they print the same and end the
//! same (decision 0029). Those in `native/` use what a browser does not have, and
//! `rules.rs` checks what they print. The runtime library counts the objects, so
//! a program that leaves one alive fails. Needs the runtime library next to `asterion`: `just runtime`.
//!
//! One test runs the listed files of one folder, and the three large folders are cut in four parts,
//! so that no test comes near the time limit of the test runner.
//!
//! `just native-on` runs them for another machine: `ASTERION_TEST_TARGET` names its target, and
//! `ASTERION_RUN_WITH` what runs its programs here.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::slice;
use std::thread;

use crate::program;

use super::{parts, same};

/// The folders of `tests/conformance`. A listed file must be in one of them.
const FOLDERS: [&str; 10] = [
    "effects",
    "expressions",
    "ffi",
    "modes",
    "modules",
    "opaque_types",
    "programs",
    "same_names",
    "traits",
    "types",
];

/// The folder `tests`.
fn tests_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests")
}

/// The lines of a list in `tests/`: files below `tests/conformance`.
fn listed_names(list: &str) -> Vec<String> {
    let list = fs::read_to_string(tests_folder().join(list)).unwrap();
    let lines = list.lines().map(str::trim);
    let files = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    files.map(str::to_owned).collect()
}

/// The files of `folder` that both targets run, sorted, of which every `of`th one from `index` on.
fn part(folder: &str, index: usize, of: usize) -> Vec<PathBuf> {
    let mut names: Vec<String> = listed_names("native.txt")
        .into_iter()
        .filter(|name| {
            name.split_once('/')
                .is_some_and(|(first, _)| first == folder)
        })
        .collect();
    names.sort();
    let root = tests_folder().join("conformance");
    let taken = names.into_iter().skip(index).step_by(of);
    taken.map(|name| root.join(name)).collect()
}

/// What to run for the file at `path`: the file itself, or when it imports files of
/// `tests/conformance`, a package with the file and those files, because alone it would not compile.
fn subject(path: &Path) -> PathBuf {
    let root = parts::root();
    let Some(name) = path
        .strip_prefix(&root)
        .ok()
        .and_then(|name| name.with_extension("").to_str().map(str::to_owned))
    else {
        return path.to_owned();
    };
    let names = parts::with_imports(slice::from_ref(&name));
    if names.len() == 1 {
        return path.to_owned();
    }
    let package = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("native-{}", name.replace('/', "-")));
    parts::copy_package(&package, &names);
    package
}

/// Why the JavaScript run did not run the tests, if it did not: the compiler refused the program
/// (two runs that fail to compile in the same way would be equal, but test nothing).
fn not_run(output: &Output) -> Option<String> {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let refused = text
        .lines()
        .any(|line| line.starts_with("error[") || line.contains("there is no module"));
    refused.then_some(text)
}

/// Results of tests without the calls in the message that every task waits: JavaScript does not know
/// those of the tasks (EFF-43).
fn without_calls_of_waiting_tasks(results: &str) -> String {
    let mut is_waiting = false;
    let mut kept = String::new();
    for line in results.lines() {
        if !line.starts_with(' ') {
            is_waiting = line.contains("every task waits, and nothing can wake one");
        }
        if !is_waiting || !line.contains(".ast:") {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    kept
}

/// What is different when the program at `path` runs on the native target, if anything.
fn difference(path: &Path) -> Option<String> {
    let subject = subject(path);
    let subject = subject.to_str().unwrap();
    let expected = program::asterion(&["test", "--target", "browser", subject]);
    if let Some(text) = not_run(&expected) {
        return Some(format!(
            "{subject}\nthe JavaScript run did not run the tests:\n{text}"
        ));
    }
    let target = env::var("ASTERION_TEST_TARGET").unwrap_or_else(|_| "native".to_owned());
    let native = program::asterion(&["test", "--target", &target, subject]);
    let printed = |output: &Output| {
        let results = program::without_times(&String::from_utf8_lossy(&output.stdout));
        without_calls_of_waiting_tasks(&results)
    };
    if printed(&native) == printed(&expected) && native.status.code() == expected.status.code() {
        return None;
    }
    Some(format!(
        "{subject}\n--- JavaScript ({:?})\n{}--- native ({:?})\n{}{}",
        expected.status.code(),
        printed(&expected),
        native.status.code(),
        printed(&native),
        String::from_utf8_lossy(&native.stderr),
    ))
}

/// Runs the files on both targets, on a few threads, and fails with every difference.
fn same_as_javascript(files: &[PathBuf]) {
    let Some(size) = Some(files.len().div_ceil(4)).filter(|size| *size > 0) else {
        return;
    };
    let differences: Vec<String> = thread::scope(|scope| {
        let running: Vec<_> = files
            .chunks(size)
            .map(|chunk| {
                scope.spawn(|| {
                    chunk
                        .iter()
                        .filter_map(|file| difference(file))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        running
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
            .collect()
    });
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn every_native_file_is_run() {
    let names = listed_names("native.txt");
    assert!(!names.is_empty());
    for name in &names {
        let folder = name.split_once('/').map(|(first, _)| first);
        assert!(
            folder.is_some_and(|folder| FOLDERS.contains(&folder)),
            "{name} is in no folder that a test runs: add a test for the folder"
        );
        let path = tests_folder().join("conformance").join(name);
        assert!(path.is_file(), "{name} is listed but does not exist");
    }
}

// [PKG-03]
#[test]
fn programs_that_only_the_native_target_runs_are_refused_for_the_browser() {
    let mut names: Vec<_> = fs::read_dir(parts::root().join("native"))
        .unwrap()
        .map(|file| file.unwrap().path().with_extension(""))
        .map(|file| format!("native/{}", file.file_name().unwrap().display()))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    let package = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("native-in-the-browser");
    parts::copy_package(&package, &names);
    let arguments = ["test", "--target", "browser", package.to_str().unwrap()];
    let errors = String::from_utf8(program::asterion(&arguments).stderr).unwrap();
    // Each error has the line with its place after the message.
    let lines: Vec<_> = errors.lines().collect();
    let places = lines.windows(2).filter_map(|pair| match pair {
        [error, place] if error.starts_with("error[PKG-03]: ") => Some(*place),
        _ => None,
    });
    let places: Vec<_> = places.collect();
    for name in names {
        let file = format!("/{name}.ast:");
        let is_refused = places.iter().any(|place| place.contains(&file));
        assert!(is_refused, "{name} is not refused\n{errors}");
    }
}

#[test]
fn native_effects_1_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 0, 6));
}

#[test]
fn native_effects_2_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 1, 6));
}

#[test]
fn native_effects_3_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 2, 6));
}

#[test]
fn native_effects_4_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 3, 6));
}

#[test]
fn native_effects_5_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 4, 6));
}

#[test]
fn native_effects_6_of_6_do_what_javascript_does() {
    same_as_javascript(&part("effects", 5, 6));
}

#[test]
fn native_expressions_1_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 0, 10));
}

#[test]
fn native_expressions_2_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 1, 10));
}

#[test]
fn native_expressions_3_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 2, 10));
}

#[test]
fn native_expressions_4_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 3, 10));
}

#[test]
fn native_expressions_5_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 4, 10));
}

#[test]
fn native_expressions_6_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 5, 10));
}

#[test]
fn native_expressions_7_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 6, 10));
}

#[test]
fn native_expressions_8_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 7, 10));
}

#[test]
fn native_expressions_9_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 8, 10));
}

#[test]
fn native_expressions_10_of_10_do_what_javascript_does() {
    same_as_javascript(&part("expressions", 9, 10));
}

#[test]
fn native_modes_1_of_2_do_what_javascript_does() {
    same_as_javascript(&part("modes", 0, 2));
}

#[test]
fn native_modes_2_of_2_do_what_javascript_does() {
    same_as_javascript(&part("modes", 1, 2));
}

#[test]
fn native_modules_1_of_2_do_what_javascript_does() {
    same_as_javascript(&part("modules", 0, 2));
}

#[test]
fn native_modules_2_of_2_do_what_javascript_does() {
    same_as_javascript(&part("modules", 1, 2));
}

#[test]
fn native_opaque_types_do_what_javascript_does() {
    same_as_javascript(&part("opaque_types", 0, 1));
}

#[test]
fn native_programs_1_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 0, 14));
}

#[test]
fn native_programs_2_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 1, 14));
}

#[test]
fn native_programs_3_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 2, 14));
}

#[test]
fn native_programs_4_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 3, 14));
}

#[test]
fn native_programs_5_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 4, 14));
}

#[test]
fn native_programs_6_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 5, 14));
}

#[test]
fn native_programs_7_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 6, 14));
}

#[test]
fn native_programs_8_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 7, 14));
}

#[test]
fn native_programs_9_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 8, 14));
}

#[test]
fn native_programs_10_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 9, 14));
}

#[test]
fn native_programs_11_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 10, 14));
}

#[test]
fn native_programs_12_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 11, 14));
}

#[test]
fn native_programs_13_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 12, 14));
}

#[test]
fn native_programs_14_of_14_do_what_javascript_does() {
    same_as_javascript(&part("programs", 13, 14));
}

#[test]
fn native_same_names_do_what_javascript_does() {
    same_as_javascript(&part("same_names", 0, 1));
}

#[test]
fn native_traits_1_of_3_do_what_javascript_does() {
    same_as_javascript(&part("traits", 0, 3));
}

#[test]
fn native_traits_2_of_3_do_what_javascript_does() {
    same_as_javascript(&part("traits", 1, 3));
}

#[test]
fn native_traits_3_of_3_do_what_javascript_does() {
    same_as_javascript(&part("traits", 2, 3));
}

#[test]
fn native_types_1_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 0, 8));
}

#[test]
fn native_types_2_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 1, 8));
}

#[test]
fn native_types_3_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 2, 8));
}

#[test]
fn native_types_4_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 3, 8));
}

#[test]
fn native_types_5_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 4, 8));
}

#[test]
fn native_types_6_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 5, 8));
}

#[test]
fn native_types_7_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 6, 8));
}

#[test]
fn native_types_8_of_8_do_what_javascript_does() {
    same_as_javascript(&part("types", 7, 8));
}

/// Changes arrays 200,000 times each in variables that a closure or a clause of a handler shares,
/// and prints whether that took less than 10 seconds. Copying the array for each change takes
/// minutes.
const SHARED: &str = "import std/clock with Clock, Duration

effect Emit {
  fn item(n: usize) -> Unit
}

fn main() -> Unit does Clock, Console {
  let count: usize = 200000
  let start = Clock.now()
  let mut items: Array[usize] = []
  let add = fn(n: usize) { items = items.push(n) }
  for n in 0..count { add(n) }
  let change = fn(n: usize) { items[n] = n + 1 }
  for n in 0..count { change(n) }
  let mut others: Array[usize] = []
  handle { for n in 0..count { Emit.item(n) } } {
    Emit.item(n) => {
      others = others.push(n)
      resume(())
    }
  }
  assert(items.len() == count && items[count - 1] == count && others.len() == count)
  print_line((Clock.now().since(start) < Duration.seconds(10)).debug())
}
";

// [EXP-07]
#[test]
fn an_array_in_a_shared_variable_is_changed_in_place_on_the_native_target() {
    let place = same::package("native_shared_arrays", SHARED);
    let ran = same::run(&place, &["--target", "native"]);
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "true\n", "{errors}");
}
