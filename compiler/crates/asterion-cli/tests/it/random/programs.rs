//! Runs programs made at random on both targets (`[ARC-18]`): they must print the same and end the
//! same. Needs the runtime library next to `asterion`: `just runtime`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::{env, fs};

use super::setting;
use crate::program;

/// The number of programs that must run on the native target, not counting the ones it refuses.
const AT_LEAST: usize = 12;

/// The kind of programs whose panics have to list the calls of the program as it was written.
const LISTS_CALLS: &str = "chains";

const REFUSED: &str = "not yet on the native target";

/// What happened to one program.
enum Outcome {
    Same,
    Skipped(String),
    Different(String),
}

/// Writes programs of a kind into a folder under the folder for temporary files of the tests. `more` are further options.
pub(super) fn write_programs(kind: &str, seed: u64, count: u64, more: &[&str]) -> PathBuf {
    let name = format!("random-programs-{kind}{}", more.concat());
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::remove_dir_all(&out).ok();
    let output = Command::new(env!("CARGO"))
        .args(["--locked", "xtask", "random-programs", "--kind", kind])
        .args(["--seed", &seed.to_string(), "--count", &count.to_string()])
        .args(more)
        .arg("--out")
        .arg(&out)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    out
}

fn printed(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The message of a panic and its calls.
fn panic_of(output: &Output) -> String {
    let errors = String::from_utf8_lossy(&output.stderr);
    errors
        .find("panic: ")
        .and_then(|at| errors.get(at..))
        .unwrap_or_default()
        .to_owned()
}

/// Runs the package on both targets and compares.
fn compare(kind: &str, package: &Path) -> Outcome {
    let path = package.to_str().unwrap();
    let expected = program::asterion(&["run", "--target", "browser", path]);
    let native = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", path])
        .env("ASTERION_CHECK_OBJECTS", "2")
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&native.stderr).into_owned();
    if errors.contains(REFUSED) {
        let reason = errors.lines().find(|line| line.contains(REFUSED));
        return Outcome::Skipped(reason.unwrap_or_default().trim().to_owned());
    }
    if kind == LISTS_CALLS {
        let as_written = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["run", "--target", "native", path])
            .env("ASTERION_FOR_DEBUGGER", "1")
            .output()
            .unwrap();
        let [calls, right] = [&native, &as_written].map(panic_of);
        if calls != right {
            return Outcome::Different(format!(
                "{path}\n--- as written\n{right}--- joined\n{calls}"
            ));
        }
    }
    // A program that does not compile says the same on both targets, and shows nothing.
    let has_run = matches!(expected.status.code(), Some(0 | 101));
    let is_same = printed(&native) == printed(&expected);
    if has_run && is_same && native.status.code() == expected.status.code() {
        return Outcome::Same;
    }
    Outcome::Different(format!(
        "{path}\n--- JavaScript ({:?})\n{}--- native ({:?})\n{}{errors}",
        expected.status.code(),
        printed(&expected),
        native.status.code(),
        printed(&native),
    ))
}

/// Programs with every kind of value and calculation.
// [ARC-18]
#[test]
fn random_programs_do_the_same_on_both_targets() {
    compare_programs("values");
}

/// Programs about what happens when: handlers, code after `resume`, `defer`, failures, and leaving
/// loops and functions early.
// [ARC-18]
#[test]
fn random_programs_do_the_same_things_in_the_same_order() {
    compare_programs("flows");
}

/// Programs whose closures, clauses, and deferred code change a variable while a function still reads its value.
/// The native ones run with the check of objects, which writes over the memory that is freed.
// [ARC-18], [ARC-14], [MODE-20]
#[test]
fn random_programs_do_the_same_if_other_code_changes_what_a_function_reads() {
    compare_programs("shared");
}

/// Programs whose loops hand their elements on in arrays. If the native one panics, its calls have to be those of the
/// program as it was written, which is what a debugger gets.
// [ARC-18], [TYP-84], [MODE-42]
#[test]
fn random_programs_do_the_same_if_their_loops_become_one() {
    compare_programs("chains");
}

/// Programs whose steps change something inside of a variable, while somebody else has the old value, the position
/// changes, or the step stops in its middle.
// [ARC-18], [EXP-07]
#[test]
fn random_programs_do_the_same_if_steps_change_something_inside_of_a_variable() {
    compare_programs("places");
}

/// Programs that sort values of random types and use them as keys of maps. They say themselves what `<` and `==` do not
/// agree with.
// [TYP-25], [TYP-91]
#[test]
fn random_programs_sort_and_find_values_of_every_type_in_the_same_way() {
    compare_programs("keys");
}

fn compare_programs(kind: &str) {
    let seed = setting::number("ASTERION_RANDOM_SEED", 7);
    let count = setting::number("ASTERION_RANDOM_COUNT", 16);
    let out = write_programs(kind, seed, count, &[]);
    let mut packages: Vec<_> = fs::read_dir(&out)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    packages.sort();
    assert_eq!(u64::try_from(packages.len()).unwrap(), count);
    let outcomes: Vec<Outcome> = thread::scope(|scope| {
        let running: Vec<_> = packages
            .chunks(packages.len().div_ceil(8).max(1))
            .map(|chunk| {
                scope.spawn(|| {
                    chunk
                        .iter()
                        .map(|path| compare(kind, path))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        running
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
            .collect()
    });
    let mut differences = Vec::new();
    let mut skipped = Vec::new();
    let mut same: usize = 0;
    for outcome in outcomes {
        match outcome {
            Outcome::Same => same += 1,
            Outcome::Skipped(reason) => skipped.push(reason),
            Outcome::Different(text) => differences.push(text),
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    // `checked_sub` and not `>=`, which Clippy refuses while `AT_LEAST` is 0.
    assert!(
        same.checked_sub(AT_LEAST).is_some(),
        "{same} programs ran on native, {AT_LEAST} were expected; refused: {skipped:?}"
    );
}
