//! Runs random programs in a request of a web server that they start themselves (PRG-100), where a panic runs the
//! deferred code on its way and ends only its request. A build for a debugger does not go through the simplifier, so it
//! says what is right. Needs the runtime library next to `asterion`: `just runtime`.

use std::path::Path;
use std::process::Command;
use std::{fs, thread};

use super::{programs, setting};
use crate::commands::{self, Outcome};

/// Runs a program with these switches. An object that is alive at its end is a mistake.
fn run(package: &Path, switches: &[(&str, &str)]) -> Outcome {
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", "native", package.to_str().unwrap()])
        .env("ASTERION_CHECK_OBJECTS", "2")
        .envs(switches.iter().copied())
        .output();
    commands::outcome(&ran.unwrap())
}

/// What the log says of each panic: the request, the message, and the calls.
fn panics(outcome: &Outcome) -> Vec<&str> {
    let lines = outcome.errors.lines();
    let lines = lines.filter(|line| line.contains("\"request panicked\""));
    lines
        .filter_map(|line| line.split_once("\"fields\":").map(|(_, fields)| fields))
        .collect()
}

/// Compares the programs of a kind, and gives the number of requests that panicked.
fn compare(kind: &str) -> usize {
    let seed = setting::number("ASTERION_RANDOM_SEED", 7);
    let count = setting::number("ASTERION_RANDOM_COUNT", 6);
    let out = programs::write_programs(kind, seed, count, &["--in-request"]);
    let packages: Vec<_> = fs::read_dir(&out)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(u64::try_from(packages.len()).unwrap(), count);
    let compared = |package: &Path| {
        let simple = run(package, &[]);
        let right = run(package, &[("ASTERION_FOR_DEBUGGER", "1")]);
        let name = package.display();
        assert_eq!(right.code, Some(0), "{name}: {}", right.errors);
        assert_eq!(
            (simple.code, &simple.output),
            (right.code, &right.output),
            "{name}: {}",
            simple.errors
        );
        assert_eq!(panics(&simple), panics(&right), "{name}");
        panics(&simple).len()
    };
    thread::scope(|scope| {
        let chunks = packages.chunks(packages.len().div_ceil(4).max(1));
        let running: Vec<_> = chunks
            .map(|chunk| scope.spawn(|| chunk.iter().map(|one| compared(one)).sum::<usize>()))
            .collect();
        running.into_iter().map(|one| one.join().unwrap()).sum()
    })
}

// [PRG-100], [ARC-18], [MODE-42]
#[test]
fn random_programs_do_the_same_things_in_a_request() {
    let panicked = compare("flows");
    assert!(panicked > 20, "only {panicked} requests panicked");
}

// [PRG-100], [ARC-18], [MODE-42]
#[test]
fn random_programs_give_back_the_same_in_a_request() {
    let panicked = compare("results");
    assert!(panicked > 20, "only {panicked} requests panicked");
}
