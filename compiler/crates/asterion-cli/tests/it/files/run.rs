//! `asterion run`.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::files::conformance::same;
use crate::files::folder;
use crate::files::packages::helpers;
use crate::program;

/// The exit code, and what was written to the standard output and the standard error.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Outcome {
    pub(super) code: Option<i32>,
    pub(super) output: String,
    pub(super) errors: String,
}

/// Runs a program as `asterion run` does without more arguments.
pub(super) fn run(path: &Path) -> Outcome {
    outcome(&["run", path.to_str().unwrap()])
}

/// Runs a page, or a program that works everywhere, as JavaScript.
pub(super) fn run_page(path: &Path) -> Outcome {
    outcome(&["run", "--target", "browser", path.to_str().unwrap()])
}

fn outcome(arguments: &[&str]) -> Outcome {
    let output = program::asterion(arguments);
    Outcome {
        code: output.status.code(),
        output: String::from_utf8(output.stdout).unwrap(),
        errors: String::from_utf8(output.stderr).unwrap(),
    }
}

/// Runs a program that consists of the module `main` on both targets, which do the same.
fn run_main(folder: &str, text: &str) -> Outcome {
    let folder = folder::empty(folder);
    fs::write(folder.join("src/main.ast"), text).unwrap();
    let (native, browser) = (run(&folder), run_page(&folder));
    assert_eq!(native, browser);
    native
}

// [PRG-01], [PRG-05], [PRG-06]
#[test]
fn a_program_writes_to_the_console() {
    let folder = folder::empty("run_console");
    let greeting = "pub fn greet(name: String) -> Unit does Console { Console.print_line(name) }
";
    let main = "import greeting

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

// [EXP-07], [EXP-30], [ARC-19]
#[test]
fn calls_that_copy_an_array_which_nobody_else_has_give_the_right_one() {
    // The conformance files may not have a warning, and each of the three functions gets one for the browser.
    let source = include_str!("calls_that_copy.ast");
    let expected = "[2, 1, 2], and [2]\n[1, 2, 1, 3, 1, 2, 1]\n[3, 2, 1]\n";
    assert_eq!(same::same_on_both("calls_that_copy", source), expected);
    let folder = folder::empty("calls_that_copy");
    fs::write(folder.join("src/main.ast"), source).unwrap();
    let path = folder.to_str().unwrap();
    let native = outcome(&["build", "--target", "native", path]);
    assert!(!native.errors.contains("warning"), "{}", native.errors);
    let checked = outcome(&["build", "--target", "browser", path]);
    let warning = "warning[EXP-07]: each call of this function copies `all`";
    assert_eq!(
        checked.errors.matches(warning).count(),
        3,
        "{}",
        checked.errors
    );
}

// [PRG-76]
#[test]
fn the_smallest_program_leaves_out_what_main_does() {
    let outcome = run_main("run_smallest", "fn main() { print_line(\"hi\") }\n");
    assert_eq!(outcome.errors, "");
    assert_eq!((outcome.output.as_str(), outcome.code), ("hi\n", Some(0)));
}

// [PRG-78], [PRG-05]
#[test]
fn main_without_effects_has_those_of_its_code() {
    let program = "import std/system/random

type Problem = | Closed
impl Display for Problem { fn display(self) -> String { \"closed\" } }

effect Store { fn load() -> i32 }

fn passing[T, E](body: fn() -> T does E) -> T does E = body()

fn main() -> ExitCode {
  defer print_line(\"done\")
  with passing
  let number = handle Store.load() + random.between(1, 6) { Store.load() => resume(1) }
  if number > CONDITION { Fail.raise(Closed) }
  exit_code(3)
}
";
    let ends = [("0", "error: closed\n", 1), ("9", "", 3)];
    for (least, errors, code) in ends {
        let outcome = run_main("run_inferred", &program.replace("CONDITION", least));
        assert_eq!(outcome.errors, errors);
        assert_eq!(
            (outcome.output.as_str(), outcome.code),
            ("done\n", Some(code))
        );
    }
}

// [PRG-76]
#[test]
fn a_build_and_an_audit_say_what_main_does() {
    let folder = folder::empty("run_says_effects");
    let main =
        "import std/time\n\nfn main() { print_line(time.Clock.now().to_unix_millis() > 0) }\n";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let path = folder.to_str().unwrap();
    let line = "the program uses Clock, Console\n";
    let audit = outcome(&["audit", path]);
    assert_eq!(
        audit.output,
        format!("{line}the program has no dependencies\n")
    );
    let build = outcome(&["build", path]);
    assert!(build.errors.ends_with(line), "{}", build.errors);
}

// [PRG-77]
#[test]
fn echo_shows_a_value_in_a_pure_function_and_gives_it_back() {
    let program = "type Cart = { items: Array[i32], name: String } deriving (Debug)

fn total(cart: Cart) -> i32 {
  let sum = echo(cart.items.fold(0, fn(a, b) a + b)) * 2
  echo(cart)
  cart.name |> echo
  sum
}

fn main() { print_line(total(Cart { items: [1, 2], name: \"a \\\"b\\\"\" })) }
";
    let outcome = run_main("run_echo", program);
    assert_eq!((outcome.output.as_str(), outcome.code), ("6\n", Some(0)));
    let lines: Vec<_> = outcome.errors.lines().collect();
    let shown = [
        "src/main.ast:4: cart.items.fold(0, fn(a, b) a + b) = 3",
        "src/main.ast:5: cart = Cart { items: [1, 2], name: \"a \\\"b\\\"\" }",
        "src/main.ast:6: cart.name = \"a \\\"b\\\"\"",
    ];
    assert_eq!(lines[lines.len() - 3..], shown, "{lines:?}");
    let warnings = lines
        .iter()
        .filter(|line| line.starts_with("warning[PRG-77]"));
    assert_eq!(warnings.count(), 3);
}

// [PRG-77]
#[test]
fn todo_stands_for_code_of_every_type() {
    let program = "fn name(id: i32) -> String { if id == 1 { \"Ada\" } else { todo() } }

fn main() {
  print_line(name(1))
  print_line(name(2))
}
";
    let outcome = run_main("run_todo", program);
    assert_eq!(
        (outcome.output.as_str(), outcome.code),
        ("Ada\n", Some(101))
    );
    let message = "panic: this still has to be written\n  src/main.ast:1 in name\n";
    assert!(outcome.errors.contains(message), "{}", outcome.errors);
}

// [TYP-18], [PRG-77]
#[test]
fn a_program_with_a_hole_runs_until_it_comes_to_it() {
    let program = "fn price(name: String) -> i32 { if name == \"tea\" { 3 } else { ?price } }

fn main() {
  print_line(price(\"tea\"))
  print_line(price(\"milk\"))
}
";
    let outcome = run_main("run_hole", program);
    assert_eq!((outcome.output.as_str(), outcome.code), ("3\n", Some(101)));
    let warning = "warning[TYP-18]: `?price` still has to be written, and should be `i32`";
    assert!(outcome.errors.contains(warning), "{}", outcome.errors);
    let message = "panic: this still has to be written\n  src/main.ast:1 in price\n";
    assert!(outcome.errors.contains(message), "{}", outcome.errors);
}

// [PRG-77], [TYP-18]
#[test]
fn a_build_refuses_what_is_still_being_worked_on() {
    let folder = folder::empty("run_unfinished");
    let path = folder.to_str().unwrap();
    let write = |text: &str| fs::write(folder.join("src/main.ast"), text).unwrap();
    write("fn main() { print_line(echo(1)) }\n");
    let why = "error: the program is not finished: it uses `echo` at src/main.ast:1. Take that \
               out first, or try the program with `asterion run`\n";
    for target in ["native", "browser"] {
        let built = outcome(&["build", "--target", target, path]);
        assert!(built.errors.ends_with(why), "{}", built.errors);
        assert_eq!(built.code, Some(1));
        assert!(!folder.join("dist").exists());
    }
    write("fn main() { print_line(1 + ?more) }\n");
    let built = outcome(&["build", path]);
    let why = "it uses `?more` at src/main.ast:1. Take that out first";
    assert!(built.errors.contains(why), "{}", built.errors);
    assert_eq!(built.code, Some(1));
    // A test is no part of what is built.
    write("fn main() { print_line(1) }\n\ntest \"a\" { echo(1) }\n");
    assert_eq!(outcome(&["build", path]).code, Some(0));
}

// [PRG-07]
#[test]
fn own_handlers_come_first() {
    let outcome = run_main(
        "run_own_handler",
        "fn work() -> Unit does Console { Console.print_line(\"a\") }

fn main() -> Unit does Console {
  handle work() {
    Console.write(text) => { Console.write(\"before\\n\"); Console.write(text); resume(()) }
    Console.write_bytes(_) => resume(())
    Console.write_error(_) => resume(())
    Console.read_line() => resume(None)
    Console.read_bytes(_) => resume([])
    Console.read_secret() => resume(None)
    Console.terminal(_) => resume(None)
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
            "fn main() -> Unit does Console, Fail[{ty}] {{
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
    let program = "type Problem = | NotFound(i32) | Closed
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
                   left:  3\n    right: 2\n  src/main.ast:4 in main\n";
    assert_eq!(
        (outcome.errors.as_str(), outcome.code),
        (message, Some(101))
    );
}

// [PRG-05]
#[test]
fn a_panic_ends_the_program() {
    let outcome = run_main("run_panic", "fn main() -> Unit { panic(\"a bug\") }\n");
    assert_eq!(outcome.errors, "panic: a bug\n  src/main.ast:1 in main\n");
    assert_eq!(outcome.code, Some(101));

    let endless = "fn f(x: i32) -> i32 { 1 + f(x) }\n\nfn main() -> Unit { let _ = f(1) }\n";
    let outcome = run_main("run_recursion", endless);
    assert_eq!(
        outcome.errors,
        "panic: the program ran out of stack\n  src/main.ast:1 in f\n  ... the same call many more \
         times\n  src/main.ast:3 in main\n"
    );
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
        "panic: text cannot be split at an empty separator\n  src/main.ast:1 in main\n"
    );
    assert_eq!(outcome.code, Some(101));
}

// [PRG-05]
#[test]
fn a_text_that_is_too_long_panics() {
    for program in [
        "fn main() -> Unit { let _ = \"a\".pad_start(1125899906842624, fill: 'x') }\n",
        "fn main() -> Unit { let _ = \"a\".pad_end(1125899906842624, fill: 'x') }\n",
        "fn main() -> Unit { let _ = \"ab\".repeat(1125899906842624) }\n",
        // A size that no machine has.
        "fn main() -> Unit { let _ = \"a\".repeat(9007199254740991) }\n",
    ] {
        let outcome = run_main("run_too_long_text", program);
        let errors = "panic: the text is too long\n  src/main.ast:1 in main\n";
        assert_eq!(outcome.errors, errors);
        assert_eq!(outcome.code, Some(101));
    }
    // A text that gets too long piece by piece. A native program would take all memory first.
    let growing = "fn main() -> Unit {\n  let mut text = \"ab\"\n  while true { text = \
                   \"${text}${text}\" }\n}\n";
    let folder = folder::empty("run_growing_text");
    fs::write(folder.join("src/main.ast"), growing).unwrap();
    let outcome = run_page(&folder);
    let errors = "panic: the text is too long\n  src/main.ast:3 in main\n";
    assert_eq!(outcome.errors, errors);
    assert_eq!(outcome.code, Some(101));
}

// [PRG-04], [PRG-05]
#[test]
fn a_panic_in_a_value_ends_the_program() {
    let program = "let bad: i32 = 1 / (1 - 1)\n\nfn main() -> Unit { let _ = bad }\n";
    let outcome = run_main("run_value_panic", program);
    assert_eq!(
        outcome.errors,
        "panic: division by zero\n  src/main.ast:1 in bad\n"
    );
    assert_eq!(outcome.code, Some(101));
}

// [PRG-01]
#[test]
fn a_library_cannot_run() {
    let folder = folder::empty("run_library");
    fs::write(folder.join("src/other.ast"), "fn main() -> Unit {}\n").unwrap();
    let outcome = run(&folder);
    let message = "a program needs a function `main` in `main.ast`, and there is no \
                   `asterion.toml` here or above: `asterion new` makes a package\n";
    assert!(outcome.errors.ends_with(message), "{}", outcome.errors);
    assert_eq!(outcome.code, Some(1));
}

// [PRG-01]
#[test]
fn a_single_file_runs_whatever_its_name_is() {
    let folder = folder::empty("run_single_file");
    let file = folder.join("hello_test.ast");
    fs::write(&file, "fn main() -> Unit does Console { print_line(7) }\n").unwrap();
    let outcome = run(&file);
    assert_eq!((outcome.output.as_str(), outcome.code), ("7\n", Some(0)));
    fs::write(&file, "fn other() -> Unit {}\n").unwrap();
    let errors = run(&file).errors;
    assert!(
        errors.ends_with("hello_test.ast: a program needs a function `main`\n"),
        "{errors}"
    );
    let data = folder.join("data.csv");
    fs::write(&data, "a,b\n").unwrap();
    let errors = run(&data).errors;
    assert!(
        errors.contains("as in `asterion run . file.txt`"),
        "{errors}"
    );
}

// [CMD-08]
#[test]
fn what_comes_after_two_dashes_is_for_the_program_in_this_folder() {
    let folder = folder::empty("run_passed");
    let main = "import std/system/env (Env)\n\n\
                fn main() -> Unit does Console, Env { print_line(Env.arguments().join(\" and \")) }\n";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let run = |arguments: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
        let output = command.args(arguments).current_dir(&folder).output();
        String::from_utf8(output.unwrap().stdout).unwrap()
    };
    assert_eq!(run(&["run", "--", "data", "--watch"]), "data and --watch\n");
    assert_eq!(run(&["run", ".", "data", "--", "x"]), "data and -- and x\n");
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
import std/encoding (Decode)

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
const ARRAY_LOOP: &str = "import std/time (Clock)
import std/core/list (List)

fn main() -> Unit does Clock, Console {
  let count: usize = 200000
  let mut zeros: List[usize] = []
  for _ in 0..count { zeros = [0, ..zeros] }
  let mut items = START
  let start = Clock.now().to_unix_millis()
  for i in 0..count { CHANGE }
  let took = Clock.now().to_unix_millis() - start
  assert(items.len() == count && items[count - 1] == count - 1)
  Console.print_line(\"${took}\")
}
";

/// How many milliseconds the loop of [`ARRAY_LOOP`] took on this target, with `items` at the start
/// and this change.
fn time_of_array_loop(name: &str, target: &str, start: &str, change: &str) -> i64 {
    let program = ARRAY_LOOP.replace("START", start).replace("CHANGE", change);
    time_of(name, target, &program)
}

/// How many milliseconds a program says that its loop took.
fn time_of(name: &str, target: &str, program: &str) -> i64 {
    let folder = folder::empty(&format!("{name}_{target}"));
    fs::write(folder.join("src/main.ast"), program).unwrap();
    let ran = outcome(&["run", "--target", target, folder.to_str().unwrap()]);
    assert_eq!((ran.errors.as_str(), ran.code), ("", Some(0)));
    ran.output.trim().parse().unwrap()
}

// [TYP-60], [EXP-07]
#[test]
fn pushing_in_a_loop_takes_time_in_proportion_to_the_length() {
    let start = "zeros.to_array().take(0)";
    for target in ["native", "browser"] {
        let took = time_of_array_loop("run_pushes", target, start, "items = items.push(i)");
        assert!(took < 20000, "200,000 pushes took {took} ms: {target}");
    }
}

// [EXP-07]
#[test]
fn changing_elements_in_a_loop_takes_time_in_proportion_to_the_length() {
    let start = "zeros.to_array()";
    for target in ["native", "browser"] {
        let took = time_of_array_loop("run_elements", target, start, "items[i] = i");
        assert!(took < 20000, "200,000 changes took {took} ms: {target}");
    }
}

// [EXP-07]
#[test]
fn pushing_from_a_closure_in_a_loop_takes_time_in_proportion_to_the_length() {
    let start = "zeros.to_array().take(0)";
    let change = "let add = fn(n: usize) { items = items.push(n) }\n    add(i)";
    for target in ["native", "browser"] {
        let took = time_of_array_loop("run_closure_pushes", target, start, change);
        assert!(took < 20000, "200,000 pushes took {took} ms: {target}");
    }
}

/// Collects 200,000 numbers into an array in a field of a record in a handler, and prints how many
/// milliseconds that took. Copying the array for each one would take minutes.
const RECORD_LOOP: &str = "import std/time (Clock)
import std/core/list (List)

type State = { items: Array[usize], count: usize }

effect Emit {
  fn item(n: usize) -> Unit
}

fn main() -> Unit does Clock, Console {
  let count: usize = 200000
  let mut zeros: List[usize] = []
  for _ in 0..count { zeros = [0, ..zeros] }
  let mut state = State { items: zeros.to_array().take(0), count: 0 }
  let start = Clock.now().to_unix_millis()
  handle { for i in 0..count { Emit.item(i) } } {
    Emit.item(i) => {
      state = { ..state, items: state.items.push(i), count: state.count + 1 }
      resume(())
    }
  }
  let took = Clock.now().to_unix_millis() - start
  assert(state.items.len() == count && state.items[count - 1] == count - 1 && state.count == count)
  Console.print_line(\"${took}\")
}
";

// [EXP-07]
#[test]
fn pushing_into_a_record_in_a_handler_takes_time_in_proportion_to_the_length() {
    for target in ["native", "browser"] {
        let took = time_of("run_record_pushes", target, RECORD_LOOP);
        assert!(took < 20000, "200,000 pushes took {took} ms: {target}");
    }
}

/// Builds a tree of 300,000 elements in a stack of open elements in a handler, with an array of
/// children in each, and prints how many milliseconds that took. Copying the array of the outer
/// element for each child would take minutes.
const STACK_LOOP: &str = "import std/time (Clock)

type Open = { name: String, children: Array[usize] }

effect Page {
  fn open(name: String) -> Unit
  fn text(n: usize) -> Unit
  fn close() -> Unit
}

fn page(count: usize) -> Unit does Page {
  Page.open(\"ul\")
  for i in 0..count {
    Page.text(i)
    if i % 2 == 0 {
      Page.open(\"li\")
      Page.text(i)
      Page.close()
    }
  }
  Page.close()
}

fn main() -> Unit does Clock, Console {
  let count: usize = 200000
  let mut stack: Array[Open] = [Open { name: \"\", children: [] }]
  let start = Clock.now().to_unix_millis()
  handle page(count) {
    Page.open(name) => {
      stack = stack.push(Open { name, children: [] })
      resume(())
    }
    Page.text(n) => {
      let last = stack.len() - 1
      stack[last] = { ..stack[last], children: stack[last].children.push(n) }
      resume(())
    }
    Page.close() => {
      let done = stack[stack.len() - 1]
      stack = stack.take(stack.len() - 1)
      let last = stack.len() - 1
      stack[last] = { ..stack[last], children: stack[last].children.push(done.children.len()) }
      resume(())
    }
  }
  let took = Clock.now().to_unix_millis() - start
  assert(stack.len() == 1 && stack[0].children == [count + count / 2])
  Console.print_line(\"${took}\")
}
";

// [EXP-07]
#[test]
fn pushing_into_records_in_a_stack_in_a_handler_takes_time_in_proportion_to_the_length() {
    for target in ["native", "browser"] {
        let took = time_of("run_stack_pushes", target, STACK_LOOP);
        assert!(took < 20000, "300,000 pushes took {took} ms: {target}");
    }
}

/// Gives two million arrays away that a variable had alone, after 300,000 others that it kept, and prints
/// how many milliseconds the two million took.
const GIVEN_LOOP: &str = "import std/time (Clock)

fn main() -> Unit does Clock, Console {
  let mut sum: usize = 0
  for i in 0..300000 {
    let mut own: Array[usize] = []
    own = own.push(i)
    sum += own.len()
  }
  let start = Clock.now().to_unix_millis()
  let mut last: Array[usize] = []
  for i in 0..2000000 {
    let mut given: Array[usize] = []
    given = given.push(i)
    last = given
  }
  let took = Clock.now().to_unix_millis() - start
  assert(sum == 300000 && last == [1999999])
  Console.print_line(\"${took}\")
}
";

// [EXP-07]
#[test]
fn giving_arrays_away_does_not_get_slower_after_many_others() {
    for target in ["native", "browser"] {
        let took = time_of("run_given_arrays", target, GIVEN_LOOP);
        assert!(took < 20000, "2,000,000 arrays took {took} ms: {target}");
    }
}

/// Writes 200,000 small parts into a writer in memory, and prints how many milliseconds that took.
const WRITER_LOOP: &str = "import std/core/stream (Writer)
import std/time (Clock)

fn main() -> Unit does Clock, Console {
  let start = Clock.now().to_unix_millis()
  let all = Writer.in_memory(fn(out) for _ in 0..200000 { out.write([1]) })
  let took = Clock.now().to_unix_millis() - start
  assert(all.len() == 200000)
  Console.print_line(\"${took}\")
}
";

// [PRG-123]
#[test]
fn writing_in_memory_takes_time_in_proportion_to_the_length() {
    for target in ["native", "browser"] {
        let took = time_of("run_writer", target, WRITER_LOOP);
        assert!(took < 20000, "200,000 parts took {took} ms: {target}");
    }
}

const FOREIGN: &str = "extern \"js\" from \"./page.js\" {\n  fn go() -> Unit does ()\n}\n\
                       fn main() -> Unit { go() }\ntest \"a\" { go() }\n";

/// The names of what `asterion` leaves in the folder for temporary files when it runs with
/// `arguments`. With `stack`, the program starts under a small limit for the stack, which also
/// limits the size of what a program can pass to another one.
fn left_behind(name: &str, arguments: &[&str], stack: Option<&str>) -> Vec<String> {
    let temporary = folder::empty(name).join("src");
    let asterion = env!("CARGO_BIN_EXE_asterion");
    let mut command = match stack {
        Some(kilobytes) => {
            let mut command = Command::new("sh");
            command.args([
                "-c",
                &format!("ulimit -s {kilobytes}; exec \"$0\" \"$@\""),
                asterion,
            ]);
            command
        }
        None => Command::new(asterion),
    };
    let status = command
        .args(arguments)
        .env("TMPDIR", &temporary)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(
        status.code().is_some(),
        "{arguments:?} was ended by a signal"
    );
    let mut names: Vec<String> = fs::read_dir(&temporary)
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// [PRG-05]
#[test]
fn no_run_or_test_leaves_a_file_for_temporary_files() {
    let ok = "fn main() -> Unit does Console { \
              Console.print_line(\"hi\") }\ntest \"a\" { assert(true) }\n";
    let panics = "fn main() -> Unit { panic(\"x\") }\ntest \"a\" { assert(false) }\n";
    let fails = "fn main() -> Unit does Fail[String] { Fail.raise(\"x\") }\n";
    let throws = "throw new Error(\"at load\");\nexport const go = () => {};\n";
    let broken = "export const go = ( => ;\n";
    let missing = "import \"./nothing.js\";\nexport const go = () => {};\n";
    let mut programs = vec![("ok", ok, ""), ("panics", panics, ""), ("fails", fails, "")];
    programs.extend([("throws", FOREIGN, throws), ("broken", FOREIGN, broken)]);
    programs.push(("missing", FOREIGN, missing));
    for (name, main, page) in programs {
        let folder = folder::empty(&format!("run_leftover_{name}"));
        fs::write(folder.join("src/main.ast"), main).unwrap();
        fs::write(folder.join("src/page.js"), page).unwrap();
        let path = folder.to_str().unwrap();
        let targets: &[&str] = if page.is_empty() {
            &["native", "browser"]
        } else {
            &["browser"]
        };
        for (command, target) in ["run", "test"]
            .into_iter()
            .flat_map(|command| targets.iter().map(move |target| (command, *target)))
        {
            let temporary = format!("run_leftover_tmp_{name}_{command}_{target}");
            let left = left_behind(&temporary, &[command, "--target", target, path], None);
            let what = format!("after `{command}` of {name} for {target}");
            assert_eq!(left, Vec::<String>::new(), "{what}");
        }
    }
}

// [PRG-05]
#[test]
fn a_workspace_leaves_no_file_for_temporary_files_either() {
    let member = "test \"a\" { assert(true) }\nfn main() -> Unit {}\n";
    let failing = "test \"a\" { assert(false) }\nfn main() -> Unit {}\n";
    let folder = helpers::folder_with(
        "run_leftover_workspace",
        &[
            (
                "asterion.toml",
                "[workspace]\npackages = [\"a\", \"b\", \"c\"]\n",
            ),
            ("a/asterion.toml", &helpers::manifest("a", &[])),
            ("a/src/main.ast", failing),
            ("b/asterion.toml", &helpers::manifest("b", &[])),
            ("b/src/main.ast", member),
            ("c/asterion.toml", &helpers::manifest("c", &[])),
            ("c/src/main.ast", member),
        ],
    );
    let left = left_behind(
        "run_leftover_workspace_tmp",
        &["test", folder.to_str().unwrap()],
        None,
    );
    assert_eq!(left, Vec::<String>::new());
}

// [PRG-05]
#[test]
fn a_program_too_large_for_the_environment_runs_from_a_file_that_is_removed() {
    let folder = folder::empty("run_leftover_large");
    fs::write(folder.join("src/main.ast"), "fn main() -> Unit {}\n").unwrap();
    let path = folder.to_str().unwrap();
    for target in ["native", "browser"] {
        let arguments = ["run", "--target", target, path];
        let temporary = format!("run_leftover_large_tmp_{target}");
        let left = left_behind(&temporary, &arguments, Some("256"));
        assert_eq!(left, Vec::<String>::new(), "{target}");
    }
}

// [MODE-26]
#[test]
fn a_panic_of_the_runtime_says_where_it_is() {
    let cases = [
        (
            "let items = [1, 2, 3]\n  let _ = items[9]",
            "there is no element at position 9 in an array with 3 elements",
        ),
        ("let zero = 0\n  let _ = 1 / zero", "division by zero"),
        (
            "let big: i32 = 2147483647\n  let _ = big + 1",
            "the result does not fit `i32`",
        ),
        (
            "let none: Option[i32] = None\n  let _ = none.expect(\"a value\")",
            "a value",
        ),
    ];
    for (code, message) in cases {
        let program = format!("fn main() -> Unit {{\n  {code}\n}}\n");
        let outcome = run_main("run_panic_place", &program);
        assert_eq!(
            outcome.errors,
            format!("panic: {message}\n  src/main.ast:3 in main\n"),
            "{code}"
        );
        assert_eq!(outcome.code, Some(101));
    }
}

// [PRG-12]
#[test]
fn arguments_that_start_with_a_minus_reach_the_program() {
    let folder = folder::empty("run_arguments");
    let program = "import std/system/env (Env)

fn main() -> Unit does Console, Env {
  for argument in Env.arguments() { Console.print_line(argument) }
}
";
    fs::write(folder.join("src/main.ast"), program).unwrap();
    let path = folder.to_str().unwrap();
    let ran = outcome(&["run", path, "--", "-lc", "--", "-", "file", "--help"]);
    assert_eq!(
        (ran.output.as_str(), ran.errors.as_str()),
        ("-lc\n--\n-\nfile\n--help\n", "")
    );
    assert_eq!(ran.code, Some(0));
}

// [MODE-42], [EXP-48]
#[test]
fn a_panic_lists_the_same_calls_on_both_targets() {
    let folder = folder::empty("run_calls_of_a_panic");
    let orders = "pub fn total(prices: Array[i64], buyers: i64) -> i64 {
  prices.map(fn(price) price / buyers).fold(0, fn(sum, price) sum + price)
}

pub fn endless(n: i64) -> i64 { 1 + endless(n + 1) }
";
    let main = "import orders
import std/async (Async)
import std/time (Duration)

fn main() -> Unit does Async {
  async.scope(fn(scope) {
    scope.spawn(fn() Async.sleep(Duration.seconds(60)))
    scope.spawn(fn() {
      Async.sleep(Duration.millis(1))
      let _ = CALL
    })
  })
}
";
    fs::write(folder.join("src/orders.ast"), orders).unwrap();
    let around = "  src/main.ast:10 in a function in main\n  src/main.ast:5 in main\n";
    let divided = "panic: division by zero\n  src/orders.ast:2 in a function in \
                   orders.total\n  src/orders.ast:2 in orders.total\n";
    let full = "panic: the program ran out of stack\n  src/orders.ast:5 in orders.endless\n  \
                ... the same call many more times\n";
    for (call, errors) in [
        ("orders.total([1, 2], 0)", divided),
        ("orders.endless(0)", full),
    ] {
        fs::write(folder.join("src/main.ast"), main.replace("CALL", call)).unwrap();
        for ran in [run(&folder), run_page(&folder)] {
            assert_eq!(ran.errors, format!("{errors}{around}"));
            assert_eq!(ran.code, Some(101));
        }
    }
}

// [PRG-02], [PRG-05], [PRG-42]
#[test]
fn main_chooses_the_exit_code_and_deferred_code_still_runs() {
    let folder = folder::empty("run_exit_code");
    let program = "fn main() -> ExitCode does Console {
  defer Console.print_line(\"closed\")
  print(\"before\")
  exit_code(7)
}
";
    fs::write(folder.join("src/main.ast"), program).unwrap();
    for outcome in [run(&folder), run_page(&folder)] {
        assert_eq!(
            (
                outcome.output.as_str(),
                outcome.errors.as_str(),
                outcome.code
            ),
            ("beforeclosed\n", "", Some(7))
        );
    }
}

// [PRG-02], [PRG-05], [PRG-42]
#[test]
fn a_main_that_waits_can_choose_the_exit_code_too() {
    let folder = folder::empty("run_exit_code_waiting");
    let program = "import std/async (Async)
import std/time (Duration)

fn main() -> ExitCode does Async, Console {
  defer Console.print_line(\"closed\")
  print(\"waiting \")
  Async.sleep(Duration.millis(1))
  exit_code(3)
}
";
    fs::write(folder.join("src/main.ast"), program).unwrap();
    for outcome in [run(&folder), run_page(&folder)] {
        assert_eq!(
            (
                outcome.output.as_str(),
                outcome.errors.as_str(),
                outcome.code
            ),
            ("waiting closed\n", "", Some(3))
        );
    }
}
