//! Runs programs made at random on both targets (`[ARC-18]`): they must print the same and end the
//! same. Needs the runtime library next to `asterion`: `just runtime`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::{env, fs};

use crate::program;

/// The number of programs that must run on the native target, not counting the ones it refuses.
const AT_LEAST: usize = 12;

const REFUSED: &str = "not yet on the native target";

/// What happened to one program.
enum Outcome {
    Same,
    Skipped(String),
    Different(String),
}

/// A number from the environment, or `default`.
fn setting(name: &str, default: u64) -> u64 {
    env::var_os(name)
        .and_then(|value| value.into_string().ok())
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

/// Writes the programs into a folder under the folder for temporary files of the tests.
fn write_programs(seed: u64, count: u64) -> PathBuf {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("random-programs");
    fs::remove_dir_all(&out).ok();
    let output = Command::new(env!("CARGO"))
        .args(["--locked", "xtask", "random-programs"])
        .args(["--seed", &seed.to_string(), "--count", &count.to_string()])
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

/// Runs the package on both targets and compares.
fn compare(package: &Path) -> Outcome {
    let path = package.to_str().unwrap();
    let expected = program::asterion(&["run", "--target", "browser", path]);
    let native = program::asterion(&["run", "--target", "native", path]);
    let errors = String::from_utf8_lossy(&native.stderr).into_owned();
    if errors.contains(REFUSED) {
        let reason = errors.lines().find(|line| line.contains(REFUSED));
        return Outcome::Skipped(reason.unwrap_or_default().trim().to_owned());
    }
    if printed(&native) == printed(&expected) && native.status.code() == expected.status.code() {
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

// [ARC-18]
#[test]
fn random_programs_do_the_same_on_both_targets() {
    let seed = setting("ASTERION_RANDOM_SEED", 7);
    let count = setting("ASTERION_RANDOM_COUNT", 16);
    let out = write_programs(seed, count);
    let mut packages: Vec<_> = fs::read_dir(&out)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    packages.sort();
    assert_eq!(u64::try_from(packages.len()).unwrap(), count);
    let outcomes: Vec<Outcome> = thread::scope(|scope| {
        let running: Vec<_> = packages
            .chunks(packages.len().div_ceil(8).max(1))
            .map(|chunk| scope.spawn(|| chunk.iter().map(|path| compare(path)).collect::<Vec<_>>()))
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
