//! `asterion run`.

use std::fs;
use std::path::Path;

use crate::files::folder;
use crate::program;

/// The exit code, and what was written to the standard output and the standard error.
pub(super) struct Outcome {
    pub(super) code: Option<i32>,
    pub(super) output: String,
    pub(super) errors: String,
}

pub(super) fn run(path: &Path) -> Outcome {
    let output = program::asterion(&["run", path.to_str().unwrap()]);
    Outcome {
        code: output.status.code(),
        output: String::from_utf8(output.stdout).unwrap(),
        errors: String::from_utf8(output.stderr).unwrap(),
    }
}

/// Runs a program that consists of the module `main`.
fn run_main(folder: &str, text: &str) -> Outcome {
    let folder = folder::empty(folder);
    fs::write(folder.join("src/main.ast"), text).unwrap();
    run(&folder)
}

// [PRG-01], [PRG-05], [PRG-06]
#[test]
fn a_program_writes_to_the_console() {
    let folder = folder::empty("run_console");
    let greeting = "import std/console with Console

pub fn greet(name: String) -> Unit does Console { Console.print_line(name) }
";
    let main = "import greeting
import std/console with Console

fn main() -> Unit does Console {
  Console.print_line(\"%s \\\"hello\\\"\")
  greeting.greet(\"Anna\")
}

test \"is left out\" { assert(false) }
";
    fs::write(folder.join("src/greeting.ast"), greeting).unwrap();
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let outcome = run(&folder);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "%s \"hello\"\nAnna\n");
    assert_eq!(outcome.code, Some(0));
}

// [PRG-07]
#[test]
fn own_handlers_come_first() {
    let outcome = run_main(
        "run_own_handler",
        "import std/console with Console

fn work() -> Unit does Console { Console.print_line(\"a\") }

fn main() -> Unit does Console {
  handle work() {
    Console.print(_) => resume(())
    Console.print_line(text) => { Console.print_line(\"before\"); Console.print_line(text); resume(()) }
    Console.read_line() => resume(None)
    Console.read_all() => resume(\"\")
  }
}
",
    );
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "before\na\n");
}

// [PRG-05]
#[test]
fn a_failure_ends_the_program() {
    for (ty, value, shown) in [
        ("String", "\"disk full\"", "disk full"),
        ("i32", "3", "3"),
        ("i64", "-3", "-3"),
        ("Bool", "true", "true"),
    ] {
        let program = format!(
            "import std/console with Console

fn main() -> Unit does Console, Fail[{ty}] {{
  defer Console.print_line(\"closed\")
  Fail.raise({value})
}}
"
        );
        let outcome = run_main("run_failure", &program);
        assert_eq!(outcome.errors, format!("error: {shown}\n"));
        assert_eq!(outcome.output, "closed\n");
        assert_eq!(outcome.code, Some(1));
    }
}

// [PRG-03], [PRG-05]
#[test]
fn every_failure_with_display_can_end_the_program() {
    let program = "import std/console with Console

type Problem = | NotFound(i32) | Closed
type Wrapped[T] = { cause: T }

impl Display for Problem {
  fn display(self) -> String {
    match self { NotFound(id) => \"there is no order ${id}\", Closed => \"closed\" }
  }
}
impl[T: Display] Display for Wrapped[T] {
  fn display(self) -> String { \"failed: ${self.cause}\" }
}

fn main() -> Unit does Console, Fail[Problem], Fail[Wrapped[Problem]] {
  defer Console.print_line(\"done\")
  if CONDITION { Fail.raise(NotFound(3)) }
  Fail.raise(Wrapped { cause: Closed })
}
";
    for (condition, shown) in [("true", "there is no order 3"), ("false", "failed: closed")] {
        let outcome = run_main("run_display", &program.replace("CONDITION", condition));
        assert_eq!(outcome.errors, format!("error: {shown}\n"));
        assert_eq!((outcome.output.as_str(), outcome.code), ("done\n", Some(1)));
    }
}

// [MOD-23]
#[test]
fn a_failed_assertion_says_which_one_it_is() {
    let program = "fn main() -> Unit {\n  let total = 1 + 2\n  assert(total == 3)\n  \
                   assert(total <= 2)\n}\n";
    let outcome = run_main("run_assertion", program);
    let message = "panic: an assertion does not hold\n  src/main.ast:4: assert(total <= 2)\n    \
                   left:  3\n    right: 2\n";
    assert_eq!(
        (outcome.errors.as_str(), outcome.code),
        (message, Some(101))
    );
}

// [PRG-05]
#[test]
fn a_panic_ends_the_program() {
    let outcome = run_main("run_panic", "fn main() -> Unit { panic(\"a bug\") }\n");
    assert_eq!(outcome.errors, "panic: a bug\n  src/main.ast:1\n");
    assert_eq!(outcome.code, Some(101));

    let endless = "fn f(x: i32) -> i32 { 1 + f(x) }\n\nfn main() -> Unit { let _ = f(1) }\n";
    let outcome = run_main("run_recursion", endless);
    assert_eq!(outcome.errors, "panic: the program ran out of stack\n");
    assert_eq!(outcome.code, Some(101));
}

// [PRG-05]
#[test]
fn splitting_text_once_at_an_empty_separator_panics() {
    let outcome = run_main(
        "run_split_once",
        "fn main() -> Unit { let _ = \"abc\".split_once(\"\") }\n",
    );
    assert_eq!(
        outcome.errors,
        "panic: text cannot be split at an empty separator\n"
    );
    assert_eq!(outcome.code, Some(101));
}

// [PRG-05]
#[test]
fn a_text_that_is_too_long_panics() {
    for program in [
        "fn main() -> Unit { let _ = \"a\".pad_start(1000000000, 'x') }\n",
        "fn main() -> Unit { let _ = \"a\".pad_end(1000000000, 'x') }\n",
        "fn main() -> Unit { let _ = \"ab\".repeat(1000000000) }\n",
        // Just above what a text can have, which every engine could still make.
        "fn main() -> Unit { let _ = \"ab\".repeat(134217729) }\n",
        "fn main() -> Unit { let part = \"ab\".repeat(100000000)\n  let _ = String.join(\"\", [part, part]) }\n",
        // A text that gets too long piece by piece.
        "fn main() -> Unit {\n  let mut text = \"ab\"\n  while true { text = \"${text}${text}\" }\n}\n",
    ] {
        let outcome = run_main("run_too_long_text", program);
        assert_eq!(outcome.errors, "panic: the text is too long\n");
        assert_eq!(outcome.code, Some(101));
    }
}

// [PRG-04], [PRG-05]
#[test]
fn a_panic_in_a_value_ends_the_program() {
    let program = "let bad: i32 = 1 / 0\n\nfn main() -> Unit { let _ = bad }\n";
    let outcome = run_main("run_value_panic", program);
    assert_eq!(outcome.errors, "panic: division by zero\n");
    assert_eq!(outcome.code, Some(101));
}

// [PRG-01]
#[test]
fn a_library_cannot_run() {
    let folder = folder::empty("run_library");
    fs::write(folder.join("src/other.ast"), "fn main() -> Unit {}\n").unwrap();
    let outcome = run(&folder);
    let message = "a program needs a function `main` in `main.ast`\n";
    assert!(outcome.errors.ends_with(message), "{}", outcome.errors);
    assert_eq!(outcome.code, Some(1));
}

#[test]
fn nothing_runs_if_there_is_an_error() {
    let outcome = run_main("run_error", "fn main() -> i32 { 1 }\n");
    assert!(outcome.errors.contains("PRG-02"), "{}", outcome.errors);
    assert_eq!((outcome.output.as_str(), outcome.code), ("", Some(1)));
}

// [MOD-17], [PRG-05]
#[test]
fn an_opaque_failure_has_the_text_of_the_type_inside() {
    let program = "
opaque type Problem = String deriving (Display)

fn main() -> Unit does Fail[Problem] { Fail.raise(Problem(\"disk full\")) }
";
    let outcome = run_main("run_opaque_failure", program);
    assert_eq!(outcome.errors, "error: disk full\n");
    assert_eq!(outcome.code, Some(1));
}

// [MOD-21]
#[test]
fn an_opaque_type_names_the_function_that_checks_what_is_read() {
    let program = "
import std/json with Decode

pub opaque type A = String deriving (Decode)
pub opaque type B = { low: i32 } deriving (Decode)
pub opaque type C = String deriving (Decode(missing))
type D = { low: i32 } deriving (Decode(check))

fn check(d: D) -> D does Fail[String] { d }

fn main() -> Unit {}
";
    let outcome = run_main("run_decode_of_opaque_types", program);
    let wanted = [
        "4 | pub opaque type A",
        "5 | pub opaque type B",
        "error[MOD-21]: name the function of this module that checks the values",
        "error[MOD-21]: this module has no function `missing`",
        "error[MOD-21]: only an `opaque` type names a function that checks its values",
    ];
    for part in wanted {
        assert!(outcome.errors.contains(part), "{part}\n{}", outcome.errors);
    }
    assert_eq!(
        outcome.errors.matches("error[").count(),
        4,
        "{}",
        outcome.errors
    );
}

/// Changes the array `items` 200,000 times in a loop with `CHANGE`, and prints how many
/// milliseconds that took. Copying the array for each change would take minutes.
const ARRAY_LOOP: &str = "import std/clock with Clock
import std/console with Console

fn main() -> Unit does Clock, Console {
  let count: usize = 200000
  let mut zeros: List[usize] = []
  for _ in 0..count { zeros = [0, ..zeros] }
  let mut items = START
  let start = Clock.now().unix_millis()
  for i in 0..count { CHANGE }
  let took = Clock.now().unix_millis() - start
  assert(items.len() == count && items[count - 1] == count - 1)
  Console.print_line(\"${took}\")
}
";

/// How many milliseconds the loop of [`ARRAY_LOOP`] took, with `items` at the start and this
/// change.
fn time_of_array_loop(folder: &str, start: &str, change: &str) -> i64 {
    let program = ARRAY_LOOP.replace("START", start).replace("CHANGE", change);
    let outcome = run_main(folder, &program);
    assert_eq!((outcome.errors.as_str(), outcome.code), ("", Some(0)));
    outcome.output.trim().parse().unwrap()
}

// [TYP-60], [EXP-07]
#[test]
fn pushing_in_a_loop_takes_time_in_proportion_to_the_length() {
    let start = "zeros.to_array().take(0)";
    let took = time_of_array_loop("run_array_pushes", start, "items = items.push(i)");
    assert!(took < 20000, "200,000 pushes took {took} ms");
}

// [EXP-07]
#[test]
fn changing_elements_in_a_loop_takes_time_in_proportion_to_the_length() {
    let start = "zeros.to_array()";
    let took = time_of_array_loop("run_array_elements", start, "items[i] = i");
    assert!(took < 20000, "200,000 changes of elements took {took} ms");
}
