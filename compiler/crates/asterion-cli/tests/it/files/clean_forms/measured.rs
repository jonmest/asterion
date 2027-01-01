//! Counts the instructions and the objects of each pair.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;

use super::costs::Cost;
use super::program::{self, Kind, LONG, Pair};

/// How many elements the functions get. What each more of them costs is counted, so what is done once falls away.
const FEW: u32 = 32;
const MANY: u32 = 64;

/// The two forms, in the order of the numbers in a line. The program does neither if it is told `input`.
const FORMS: [&str; 2] = ["clean", "by_hand"];

/// A tool or a program next to `asterion`.
fn beside(name: &str) -> PathBuf {
    Path::new(env!("CARGO_BIN_EXE_asterion")).with_file_name(name)
}

/// Whether the runtime library was built with all optimizations.
pub(super) fn is_optimized() -> bool {
    let asked = Command::new(beside("asterion-steps"))
        .arg("--is-optimized")
        .output();
    let output = succeeded(asked.expect("`just runtime` builds `asterion-steps`"));
    output.stdout == b"true\n"
}

fn succeeded(output: Output) -> Output {
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    output
}

/// Builds the program in a folder of its own, and gives its file.
fn built(pairs: &[Pair], kind: Kind) -> PathBuf {
    let name = match kind {
        Kind::Plain => "abstractions",
        Kind::Server => "abstractions_with_a_server",
    };
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(folder.join("src")).unwrap();
    for pair in pairs {
        let file = format!("{}.ast", pair.subject);
        fs::copy(
            program::folder().join(&file),
            folder.join("src").join(&file),
        )
        .unwrap();
    }
    fs::write(
        folder.join("src/main.ast"),
        program::program_of(pairs, kind),
    )
    .unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native"])
        .arg(&folder)
        .output();
    succeeded(build.unwrap());
    folder.join("dist/main")
}

/// The instructions of one form of a pair, and what it gave.
fn instructions(program: &Path, title: &str, form: &str, count: u32) -> (f64, String) {
    let counted = Command::new(beside("asterion-steps"))
        .arg(program)
        .args([title, form, &count.to_string(), "show"])
        .output();
    let output = succeeded(counted.expect("`just runtime` builds `asterion-steps`"));
    let text = String::from_utf8(output.stdout).unwrap();
    let (result, steps) = text.split_once("steps: ").unwrap();
    let steps = steps.strip_suffix(" counted\n").unwrap();
    (steps.parse().unwrap(), result.to_owned())
}

/// How many objects the program makes for one form of a pair, with those of what the form gets.
fn objects(program: &Path, title: &str, form: &str, count: u32) -> f64 {
    let ran = Command::new(program)
        .args([title, form, &count.to_string(), "hide"])
        .env("ASTERION_CHECK_OBJECTS", "1")
        .output();
    let output = succeeded(ran.unwrap());
    let errors = String::from_utf8(output.stderr).unwrap();
    let made = errors
        .lines()
        .find_map(|line| program::between(line, "objects made: ", ","));
    made.unwrap().parse().unwrap()
}

/// What one element costs in both forms of a pair.
fn cost_of(program: &Path, pair: &Pair) -> Cost {
    let title = pair.title();
    let is_long = LONG.contains(&pair.subject.as_str());
    let more = f64::from(MANY - FEW) / if is_long { 4.0 } else { 1.0 };
    let each = |[few, many]: [f64; 2]| ((many - few) / more * 10.0).round() / 10.0;
    let [few, many] = [FEW, MANY].map(|count| {
        let [clean, by_hand] = FORMS.map(|form| instructions(program, &title, form, count));
        assert_eq!(clean.1, by_hand.1, "both forms of {title} give the same");
        [clean.0, by_hand.0]
    });
    let made = |form: &str| [FEW, MANY].map(|count| objects(program, &title, form, count));
    let [few_of_input, many_of_input] = made("input");
    Cost {
        instructions: [each([few[0], many[0]]), each([few[1], many[1]])],
        objects: FORMS.map(|form| {
            let [few, many] = made(form);
            each([few - few_of_input, many - many_of_input])
        }),
    }
}

/// What each pair costs today in a program of some kind. The processor stops after each instruction, so each subject has
/// a thread.
pub(super) fn costs(pairs: &[Pair], kind: Kind) -> BTreeMap<String, Cost> {
    let program = &built(pairs, kind);
    thread::scope(|scope| {
        let subjects = pairs.chunk_by(|one, other| one.subject == other.subject);
        let subjects = subjects.map(|pairs| {
            let costs = pairs
                .iter()
                .map(|pair| (pair.title(), cost_of(program, pair)));
            scope.spawn(|| costs.collect::<Vec<_>>())
        });
        let subjects: Vec<_> = subjects.collect();
        let costs = subjects.into_iter().flat_map(|costs| costs.join().unwrap());
        costs.collect()
    })
}
