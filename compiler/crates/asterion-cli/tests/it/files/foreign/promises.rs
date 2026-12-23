//! Foreign functions that return a promise, which a task waits for (FFI-12).

use std::fs;
use std::process::Command;

use crate::files::folder;
use crate::program;

/// What a run printed, and its exit code.
#[derive(Debug, PartialEq, Eq)]
struct Ran {
    code: Option<i32>,
    output: String,
    errors: String,
}

/// Runs the module `main` with `page.js` next to it, with `asterion run` and with Node after
/// `asterion build`, which have to do the same.
fn run_both(name: &str, main: &str, page: &str) -> Ran {
    let [ran, node] = run_twice(name, main, page);
    assert_eq!(ran, node, "{name}: `asterion run` and Node differ");
    ran
}

/// Runs the module `main` with `asterion run`, and with Node after `asterion build`.
fn run_twice(name: &str, main: &str, page: &str) -> [Ran; 2] {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), main).unwrap();
    fs::write(folder.join("src/page.js"), page).unwrap();
    let ran = program::asterion(&["run", "--target", "browser", folder.to_str().unwrap()]);
    let ran = Ran {
        code: ran.status.code(),
        output: String::from_utf8(ran.stdout).unwrap(),
        errors: String::from_utf8(ran.stderr).unwrap(),
    };
    let built = program::asterion(&["build", "--target", "browser", folder.to_str().unwrap()]);
    assert!(built.status.success(), "{name}: {built:?}");
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    let node = Ran {
        code: node.status.code(),
        output: String::from_utf8(node.stdout).unwrap(),
        errors: String::from_utf8(node.stderr).unwrap(),
    };
    [ran, node]
}

const HEAD: &str = r"import std/async with Async
import std/foreign with IO
";

/// The import of `Duration`, for programs that use it.
const CLOCK: &str = "import std/clock with Duration\n";

/// A promise that `release` resolves, and one that never settles.
const PAGE: &str = "let release = () => {};
export const next_value = () => new Promise((resolve) => { release = resolve; });
export const release_with = (value) => release(value);
export const never = () => new Promise(() => {});
export const plain = (value) => value + 1;
export const rejected = () => Promise.reject(new Error(\"no answer\"));
export const wrong = () => Promise.resolve(3.5);
export const reject_later = () => new Promise((_, reject) => setTimeout(() => reject(new Error(\"late\")), 20));
";

const EXTERN: &str = r#"
extern "js" from "./page.js" {
  fn next_value() -> i32 does IO, Async
  fn release_with(value: i32) -> Unit does IO
  fn never() -> Unit does IO, Async
  fn plain(value: i32) -> i32 does IO, Async
  fn rejected() -> i32 does IO, Async
  fn wrong() -> i32 does IO, Async
  fn reject_later() -> Unit does IO, Async
}
"#;

fn program(imports: &str, main: &str) -> String {
    format!("{imports}{HEAD}{EXTERN}\n{main}")
}

// [FFI-12], [EFF-21]
#[test]
fn other_tasks_run_while_one_waits_for_a_promise() {
    let main = program(
        CLOCK,
        r#"import std/core/console

fn main() -> Unit does IO, Async, Console {
  async.scope(fn(scope) {
    scope.start(fn() {
      Console.print_line("waits")
      let value = next_value()
      Console.print_line("got ${value}")
    })
    scope.start(fn() {
      for count in [1, 2, 3] {
        Console.print_line("counts ${count}")
        Async.sleep(Duration.millis(1))
      }
      release_with(42)
      Console.print_line("released")
    })
  })
  Console.print_line("plain ${plain(1)} ${apply(plain, 2)}")
}

fn apply(f: fn(i32) -> i32 does (IO, Async), value: i32) -> i32 does IO, Async { f(value) }
"#,
    );
    let ran = run_both("foreign_promise_tasks", &main, PAGE);
    let expected = "waits\ncounts 1\ncounts 2\ncounts 3\nreleased\ngot 42\nplain 2 3\n";
    assert_eq!(ran.output, expected, "{}", ran.errors);
    assert_eq!(ran.code, Some(0));
}

// [FFI-12]
#[test]
fn a_rejected_promise_is_an_exception_of_foreign_code() {
    let main = program(
        "",
        r#"import std/core/console

fn main() -> Unit does IO, Async, Console {
  defer Console.print_line("deferred")
  let value = rejected()
  Console.print_line("got ${value}")
}
"#,
    );
    for ran in run_twice("foreign_promise_rejected", &main, PAGE) {
        assert_eq!(ran.output, "deferred\n");
        assert!(ran.errors.contains("Error: no answer"), "{}", ran.errors);
        assert_eq!(ran.code, Some(1));
    }
}

// [FFI-12], [FFI-23]
#[test]
fn the_value_of_a_promise_is_checked() {
    let main = program(
        "",
        r#"import std/core/console

fn main() -> Unit does IO, Async, Console {
  Console.print_line("got ${wrong()}")
}
"#,
    );
    let ran = run_both("foreign_promise_wrong", &main, PAGE);
    assert_eq!(ran.output, "");
    let message = "panic: the foreign function `wrong` resolved its promise with a value that is \
                   not `i32`\n  src/main.ast:16 in main\n";
    assert_eq!(ran.errors, message);
    assert_eq!(ran.code, Some(101));
}

// [FFI-12], [EFF-36], [EFF-46]
#[test]
fn a_time_limit_ends_a_wait_for_a_promise() {
    let main = program(
        CLOCK,
        r#"import std/core/console

fn main() -> Unit does IO, Async, Console {
  let ended = async.timeout(Duration.millis(10), fn() {
    defer Console.print_line("deferred")
    never()
    Console.print_line("never settled")
  })
  match ended {
    Some(_) => Console.print_line("done")
    None => Console.print_line("too late")
  }
}
"#,
    );
    let ran = run_both("foreign_promise_timeout", &main, PAGE);
    assert_eq!(ran.output, "deferred\ntoo late\n", "{}", ran.errors);
    assert_eq!(ran.code, Some(0));
}

// [FFI-12], [EFF-36]
#[test]
fn a_promise_that_is_rejected_after_its_task_was_cancelled_is_dropped() {
    let main = program(
        CLOCK,
        r#"import std/core/console

fn main() -> Unit does IO, Async, Console {
  let ended = async.timeout(Duration.millis(1), fn() reject_later())
  Console.print_line("cancelled ${ended.is_none()}")
  Async.sleep(Duration.millis(50))
  Console.print_line("still here")
}
"#,
    );
    let ran = run_both("foreign_promise_late", &main, PAGE);
    assert_eq!(ran.output, "cancelled true\nstill here\n", "{}", ran.errors);
    assert_eq!(ran.errors, "");
    assert_eq!(ran.code, Some(0));
}

// [FFI-12], [EFF-24], [MOD-23]
#[test]
fn a_test_cannot_wait_for_a_promise_in_a_simulation() {
    let folder = folder::empty("foreign_promise_simulated");
    let main = r#"import std/async with Async

extern "js" from "./page.js" {
  fn soon() -> i32 does Async
}

test "a simulation does not wait for foreign code" {
  assert(async.simulate(fn() soon()) == 1)
}

test "the next test runs" {
  assert(async.simulate(fn() 1) == 1)
}
"#;
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let page = "export const soon = () => Promise.resolve(1);\n";
    fs::write(folder.join("src/page.js"), page).unwrap();
    let output = program::asterion(&["test", "--target", "browser", folder.to_str().unwrap()]);
    let expected = "failed main: a simulation does not wait for foreign code: the foreign function \
                    `soon` waits for a promise, which `async.simulate` cannot do\n  \
                    src/main.ast:8 in a function in test \"a simulation does not wait for foreign \
                    code\"\n  src/main.ast:8 in test \"a simulation does not wait for foreign \
                    code\"\nok main: the next test runs\n1 of 2 tests passed\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    assert_eq!(output.status.code(), Some(1));
}

// [FFI-12], [FFI-27]
#[test]
fn a_handler_of_the_program_does_not_answer_while_a_promise_is_pending() {
    let main = r#"import std/async with Async
import std/foreign with IO

effect Counter { fn next() -> i32 }

extern "js" from "./page.js" {
  fn call_while_pending(run: kept fn() -> Unit does Counter) -> Unit does IO, Async, Counter
}

fn main() -> Unit does IO, Async, Console {
  handle call_while_pending(fn() { let _ = Counter.next() }) {
    Counter.next() => resume(1)
  }
  Console.print_line("not reached")
}
"#;
    let page = "export const call_while_pending = (run) => new Promise((resolve) => {\n  \
                setTimeout(() => { run(); resolve(); }, 1);\n});\n";
    let ran = run_both("foreign_promise_pending_call", main, page);
    assert_eq!(ran.output, "");
    let message = "panic: `Counter` has no handler: foreign code called a function after \
                   `call_while_pending` returned, and the handlers of the program around that \
                   call answer only while it runs\n  src/main.ast:12 in a function in main\n";
    assert_eq!(ran.errors, message);
    assert_eq!(ran.code, Some(101));
}

// [PRG-05], [FFI-12]
#[test]
fn a_program_that_ends_while_main_waits_for_a_promise_is_a_panic() {
    let main = program(
        "",
        r#"import std/core/console

fn main() -> Unit does IO, Async, Console {
  Console.print_line("before")
  never()
  Console.print_line("after")
}
"#,
    );
    let ran = run_both("foreign_promise_forever", &main, PAGE);
    assert_eq!(ran.output, "before\n");
    let message = "panic: the program ended while `main` waited for the foreign function `never`\n";
    assert_eq!(ran.errors, message);
    assert_eq!(ran.code, Some(101));
}

// [PRG-05], [FFI-12]
#[test]
fn a_program_that_ends_while_a_task_waits_for_a_promise_is_a_panic() {
    let main = program(
        "",
        r#"import std/core/console

fn main() -> Unit does IO, Async, Console {
  async.scope(fn(scope) {
    scope.start(fn() {
      Console.print_line("task")
      never()
    })
  })
  Console.print_line("after")
}
"#,
    );
    let ran = run_both("foreign_promise_task_forever", &main, PAGE);
    assert_eq!(ran.output, "task\n");
    let message =
        "panic: the program ended while a task of `main` waited for the foreign function `never`\n";
    assert_eq!(ran.errors, message);
    assert_eq!(ran.code, Some(101));
}
