//! What a closure costs in a loop when it passes through another function (`[TYP-84]`).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::files::folder;

/// How many elements each count runs on. The difference divided by their number is what one element costs.
const FEW: usize = 8;
const MANY: usize = 64;

/// The program counts two forms of the same loop around the marks: the clean form passes the change through
/// a function that keeps it in a record, and the other writes it out by hand.
const PROGRAM: &str = r#"import std/system/console
import std/system/env (Env)

type Runner = { run: fn(Array[i64]) -> i64 }

fn runner(items: Array[i64], change: kept fn(i64) -> i64) -> Runner {
  Runner { run: fn(items) {
    let mut sum = 0i64
    for item in items { sum += change(item) }
    sum
  } }
}

fn repeated(runner: Runner, items: Array[i64]) -> i64 {
  let mut total = 0i64
  for _ in 0..3 { total += (runner.run)(items) }
  total
}

fn clean(items: Array[i64]) -> i64 {
  let by = items.len().to_i64()
  repeated(runner(items, fn(item) item * by + 1), items)
}

fn by_hand(items: Array[i64]) -> i64 {
  let by = items.len().to_i64()
  let mut total = 0i64
  for _ in 0..3 {
    let mut sum = 0i64
    for item in items { sum += item * by + 1 }
    total += sum
  }
  total
}

fn mark(text: String) -> Unit does Console { console.print_error("mark: ${text}") }

fn main() {
  let [text] = Env.arguments() else { return }
  let count = usize.parse(text).expect("a number")
  let items: Array[i64] = (0..count).map(fn(i) i.to_i64())
  mark("clean")
  let clean_result = clean(items)
  mark("-")
  mark("by_hand")
  let hand_result = by_hand(items)
  mark("-")
  print_line("${clean_result} ${hand_result}")
}
"#;

/// Builds the program into a folder of its own.
fn built() -> PathBuf {
    let folder = folder::empty("closure_in_a_loop");
    folder::write(&folder.join("src/main.ast"), PROGRAM);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native", folder.to_str().unwrap()])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success(), "{errors}");
    folder.join("dist/main")
}

/// The instructions of each form for one count, and what the program printed.
fn counted(program: &Path, count: usize) -> ([u64; 2], String) {
    let steps = Path::new(env!("CARGO_BIN_EXE_asterion")).with_file_name("asterion-steps");
    let ran = Command::new(&steps)
        .arg(program)
        .arg(count.to_string())
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{errors}");
    let stdout = String::from_utf8_lossy(&ran.stdout);
    let result = stdout
        .lines()
        .find(|line| !line.starts_with("steps: "))
        .unwrap_or_default()
        .to_owned();
    let steps_of = |name: &str| {
        stdout
            .lines()
            .find_map(|line| {
                let rest = line.strip_prefix("steps: ")?;
                let (number, mark) = rest.split_once(' ')?;
                (mark == name).then(|| number.parse().unwrap())
            })
            .unwrap_or_else(|| panic!("no count for {name} in {stdout}"))
    };
    let clean = steps_of("clean");
    let hand = steps_of("by_hand");
    ([clean, hand], result)
}

// [TYP-84]
#[test]
fn a_closure_that_a_function_keeps_runs_without_a_call_for_each_item() {
    let program = built();
    let ([few_clean, few_hand], few) = counted(&program, FEW);
    let ([many_clean, many_hand], many) = counted(&program, MANY);
    let agrees = |text: &str| text.split_once(' ').is_some_and(|(a, b)| a == b);
    assert!(agrees(&few) && agrees(&many), "{few} and {many}");
    let span = u64::try_from(MANY - FEW).expect("a small difference");
    let clean = many_clean - few_clean;
    let hand = many_hand - few_hand;
    // The closure is known where it is made, so the loop costs what the loop written by hand costs. The
    // captured `by` can still cost a check that the hand-written loop knows it does not need.
    assert!(
        clean <= hand + 12 * span,
        "clean {clean} steps, by hand {hand}"
    );
    assert!(
        clean < 90 * span,
        "the closure still costs a call: {clean} steps against {hand}"
    );
}
