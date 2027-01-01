//! Loops that hand on an array and become one loop (decision 0124): what they no longer make, and that everything else
//! stays as it was.
//!
//! Each program runs three times: natively, natively as for a debugger, where nothing is joined, and in JavaScript.
//! All three have to write the same and end the same, and the two native ones have to list the same calls of a panic.
//! Needs the runtime library next to `asterion`: `just runtime`.

use std::path::Path;
use std::process::Command;

use crate::commands::{self, Outcome};
use crate::counts::waste;
use crate::files::folder;

/// The programs, each after its name, and what they write. The line and the function of each call of a panic come after
/// its message. All begin with the same declarations, so the first line of their own is the 19th.
const PROGRAMS: &str = include_str!("chains/programs.txt");

/// Runs a program on a target.
fn run(file: &Path, target: &str, switches: &[(&str, &str)]) -> Outcome {
    let ran = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["run", "--target", target, file.to_str().unwrap()])
        .envs(switches.iter().copied())
        .output();
    commands::outcome(&ran.unwrap())
}

/// Runs a program in all three ways, which all have to write the same.
fn assert_same(name: &str, declarations: &str, program: &str) {
    let (code, expected) = program.split_once("--- writes\n").unwrap();
    let file = folder::empty(&format!("chains_{name}")).join("main.ast");
    folder::write(&file, &format!("{declarations}{code}"));
    let joined = run(&file, "native", &[("ASTERION_CHECK_OBJECTS", "2")]);
    let as_written = run(&file, "native", &[("ASTERION_FOR_DEBUGGER", "1")]);
    let page = run(&file, "browser", &[]);
    for (how, outcome) in [("joined", &joined), ("as written", &as_written)] {
        let written = format!("{}{}", outcome.output, panic_of(outcome));
        assert_eq!(written, expected, "{name}, {how}: {}", outcome.errors);
    }
    assert_eq!(
        (page.code, page.output),
        (joined.code, joined.output),
        "{name}, in JavaScript"
    );
}

/// The message of a panic and its calls, without the path of the file.
fn panic_of(outcome: &Outcome) -> String {
    let lines = outcome.errors.lines();
    let from = lines.skip_while(|line| !line.starts_with("panic: "));
    let calls = from.take_while(|line| line.starts_with("panic: ") || line.starts_with("  "));
    let lines = calls.map(|line| {
        let place = line.rsplit_once("main.ast:");
        format!("{}\n", place.map_or(line.trim(), |(_, place)| place))
    });
    lines.collect()
}

/// Two steps that can both panic, in each order; variables that closures change; effects and failures in one step and
/// in both; and an early end before a panic.
// [ARC-11], [TYP-84], [MODE-42]
#[test]
fn joined_loops_do_the_same_and_list_the_same_calls() {
    let mut programs = PROGRAMS
        .split("=== ")
        .filter_map(|one| one.split_once('\n'));
    let (_, declarations) = programs.next().unwrap();
    let mut count = 0;
    for (name, program) in programs {
        assert_same(name, declarations, program);
        count += 1;
    }
    assert_eq!(count, 12);
}

/// The usual steps, one after the other: none of them makes an array, a pair, or anything else.
// [ARC-11], [TYP-84]
#[test]
fn steps_that_hand_on_their_elements_make_nothing() {
    let chains = [
        ("sum", "a.map(fn(n) n * 3).filter(fn(n) n % 2 == 0).sum()"),
        (
            "fold",
            "a.filter_map(fn(n) if n > 3 { Some(n) } else { None }).fold(0, fn(s, n) s + n)",
        ),
        ("zip", "a.zip(b).map(fn((x, y)) x * y).sum()"),
        (
            "enumerate",
            "a.enumerate().filter(fn((at, _)) at != 3).map(fn((_, n)) n).sum()",
        ),
        ("max", "a.map(fn(n) n + 1).max().unwrap_or(0)"),
        (
            "count",
            "a.map(fn(n) n + 1).count(fn(n) n % 3 == 0).to_i64()",
        ),
        ("find", "a.map(fn(n) n + 1).find(fn(n) n > 7).unwrap_or(0)"),
        (
            "any",
            "if a.map(fn(n) n + 1).any(fn(n) n > 7) { 1 } else { 0 }",
        ),
        (
            "all",
            "if a.filter(fn(n) n > 1).all(fn(n) n > 1) { 1 } else { 0 }",
        ),
        ("len", "a.filter(fn(n) n > 1).len().to_i64()"),
        (
            "range",
            "(1..=round).map(fn(n) n * n).filter(fn(n) n % 3 == 0).sum()",
        ),
        ("nested", "a.map(fn(n) b.map(fn(m) m * n).sum()).sum()"),
        (
            "changes",
            "{ let mut seen: i64 = 0; a.map(fn(n) { seen += n; n + 1 }).filter(fn(n) n > 2).sum() + seen }",
        ),
        (
            "loop",
            "{ let mut sum: i64 = 0; for n in a.filter(fn(n) n > 2) { sum += n }; sum }",
        ),
    ];
    for (name, chain) in chains {
        let declarations =
            format!("fn one(a: Array[i64], b: Array[i64], round: i64) -> i64 {{ {chain} }}");
        let main = "  let a: Array[i64] = [5, 3, 8, 1, 9, 2]
  let mut last: i64 = 0
  for round in 0..ROUNDS { last = (last + one(a, a, round % 7)) % 1000 }
  print_line(\"${last}\")";
        waste::assert_makes_nothing(&format!("chain_{name}"), &declarations, main);
    }
}
