//! Runs the programs on a target, and compares what they write with the model.

use super::model::state;
use super::{making, steps};
use crate::files::folder;
use crate::random::setting;

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;

/// How a run of many programs ended.
enum Ran {
    /// With a line for each program.
    Whole(Vec<String>),
    /// With this message about a mistake.
    Stopped(String),
}

/// What `runs.ast` writes for these programs in this way, a line for each. If it does not come to its
/// end, this looks for one program that is the reason.
fn run(target: &str, way: &str, programs: &[Vec<i64>]) -> Vec<String> {
    match run_all(target, way, programs) {
        Ran::Whole(lines) => lines,
        Ran::Stopped(errors) => {
            if let [program] = programs {
                panic!(
                    "{target}: {}\n{}\n{errors}",
                    written(program),
                    explained(program)
                );
            }
            let (first, second) = programs.split_at(programs.len() / 2);
            let mut lines = run(target, way, first);
            lines.extend(run(target, way, second));
            lines
        }
    }
}

/// The steps of a program, and what they should do.
fn explained(program: &[i64]) -> String {
    let steps = steps::read(program);
    let expected = state::run(&steps).unwrap_or_default();
    format!("{}  model: {expected}", steps::shown(&steps, 1))
}

/// Runs the programs in one process.
fn run_all(target: &str, way: &str, programs: &[Vec<i64>]) -> Ran {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("tasks-{target}-{way}"));
    folder::create(&folder);
    let file = folder.join("main.ast");
    folder::write(&file, include_str!("runs.ast"));
    let mut child = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", target, file.to_str().unwrap()])
        .env("ASTERION_CHECK_OBJECTS", "2")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let lines: Vec<String> = programs.iter().map(|program| written(program)).collect();
    let mut input = child.stdin.take().unwrap();
    let text = format!("{way}\n{}", lines.join("\n"));
    let output = thread::scope(|scope| {
        let writing = scope.spawn(move || input.write_all(text.as_bytes()));
        let output = child.wait_with_output().unwrap();
        writing.join().unwrap().unwrap();
        output
    });
    if !output.status.success() {
        return Ran::Stopped(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let printed = String::from_utf8_lossy(&output.stdout);
    Ran::Whole(printed.lines().map(str::to_owned).collect())
}

fn written(program: &[i64]) -> String {
    let numbers: Vec<String> = program.iter().map(ToString::to_string).collect();
    numbers.join(" ")
}

/// The programs, the shortest first, so that the first one that is different is the shortest. The
/// variable `ASTERION_RANDOM_PROGRAM` has one that a message showed, to look at it again.
fn programs() -> Vec<Vec<i64>> {
    if let Some(numbers) = setting::text("ASTERION_RANDOM_PROGRAM") {
        let numbers = numbers.split(' ').map(|number| number.parse().unwrap());
        return vec![numbers.collect()];
    }
    let seed = setting::number("ASTERION_RANDOM_SEED", 7);
    let count = setting::number("ASTERION_RANDOM_COUNT", 3000);
    // A program in which every task waits at some time ends with a panic, and is none for this.
    let mut programs: Vec<_> = (0..count)
        .map(|number| making::program(seed, number))
        .filter(|program| state::run(&steps::read(program)).is_some())
        .collect();
    programs.sort_by_key(Vec::len);
    assert!(
        programs.len() > usize::try_from(count / 2).unwrap(),
        "most programs come to an end"
    );
    programs
}

/// Compares what a target does with the model. Shows the shortest program that is different.
fn compare(target: &str) {
    let programs = programs();
    let lines = run(target, "simulated", &programs);
    assert_eq!(lines.len(), programs.len(), "a line for each program");
    let different = programs
        .iter()
        .zip(&lines)
        .find(|(program, line)| state::run(&steps::read(program)).as_ref() != Some(*line));
    if let Some((program, line)) = different {
        panic!(
            "{target}: {}\n{}\n  found: {line}",
            written(program),
            explained(program)
        );
    }
}

// [EFF-24]
#[test]
fn tasks_of_random_programs_do_what_the_model_says_on_native() {
    compare("native");
}

// [EFF-24]
#[test]
fn tasks_of_random_programs_do_what_the_model_says_on_javascript() {
    compare("browser");
}

/// Runs programs with the tasks of `main`, whose order nobody knows, and looks at what holds in every
/// order: how many tasks have a lock, that each value comes once, and that nothing stays behind.
fn compare_at_once(target: &str, most: usize) {
    let mut programs = programs();
    // Nothing ends deferred code that waits for another task.
    programs.retain(|program| !steps::waits_for_others(&steps::read(program)));
    // The longest ones have the most tasks at the same time.
    programs.reverse();
    programs.truncate(most);
    let lines = run(target, "at once", &programs);
    let mut found = programs.iter().zip(&lines);
    if let Some((program, line)) = found.find(|(_, line)| !line.is_empty()) {
        panic!(
            "{target}: {}\n{}\n  found: {line}",
            written(program),
            explained(program)
        );
    }
}

// [EFF-32]
#[test]
fn tasks_of_random_programs_that_run_at_the_same_time_leave_nothing_behind_on_native() {
    compare_at_once("native", 2000);
}

// [EFF-32]
#[test]
fn tasks_of_random_programs_that_take_turns_leave_nothing_behind_on_javascript() {
    compare_at_once("browser", 1000);
}
