//! Effects of functions that JavaScript calls.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

use crate::files::folder;
use crate::files::foreign::page;
use crate::files::run;
use crate::program;

const ROWS: &str = r#"import std/console with Console
import std/foreign with IO

effect Counter { fn next() -> i32 }

type Handlers = { on_click: fn() -> Unit does Console }

extern "js" from "./page.js" {
  fn missing(run: kept fn() -> Unit does Console) -> Unit does IO
  fn in_record(handlers: Handlers) -> Unit does IO, Counter
  fn extra(run: kept fn() -> Unit does Console) -> Unit does IO, Console, Counter
  fn generic[E](run: kept fn() -> Unit does E) -> Unit does IO, E
  fn from_javascript() -> fn(fn() -> Unit does Console) -> Unit does IO does IO
}

fn main() -> Unit does IO {}
"#;

// [FFI-22], [FFI-27]
#[test]
fn the_row_of_a_foreign_function_names_the_effects_of_its_callbacks() {
    let outcome = page::run_with_page("foreign_rows", ROWS, "");
    assert_eq!(outcome.code, Some(1));
    let not_in_row = "error[FFI-27]: foreign code can call this function while the function that \
                      gets it runs, so the row of that function needs every effect of this one";
    assert_eq!(
        outcome.errors.matches(not_in_row).count(),
        3,
        "{}",
        outcome.errors
    );
    let extra = "error[FFI-22]: a foreign function can have only the effects `IO` and `Async`, \
                 and the effects of the functions that it passes to foreign code";
    assert!(outcome.errors.contains(extra), "{}", outcome.errors);
    assert!(
        outcome.errors.contains("main.ast:11:75"),
        "{}",
        outcome.errors
    );
    let generic = "error[FFI-27]: type parameters for effects in foreign functions are not \
                   supported yet";
    assert!(outcome.errors.contains(generic), "{}", outcome.errors);
    assert!(
        outcome.errors.contains("main.ast:12:14"),
        "{}",
        outcome.errors
    );
}

const SYSTEM: &str = r#"import std/time with Clock, Time
import std/console with Console
import std/foreign with IO

extern "js" from "./page.js" {
  fn now(run: kept fn(String) -> Unit does (Console, Clock)) -> Unit does IO, Console, Clock
  fn later(run: kept fn(String) -> Unit does (Console, Clock)) -> Unit does IO, Console, Clock
}

fn show(when: String) -> Unit does Console, Clock {
  Console.print_line("${when}: the clock runs: ${Time.to_unix_millis(Clock.now()) > 0}")
}

fn main() -> Unit does Console, Clock, IO {
  now(show)
  later(show)
  Console.print_line("main is done")
}
"#;

const SYSTEM_PAGE: &str = r#"export const now = (run) => run("now");
export const later = (run) => {
  setTimeout(() => run("later"), 1);
  setTimeout(() => run("after main"), 20);
};
"#;

// [FFI-27], [PRG-06]
#[test]
fn callbacks_use_the_real_handlers_also_after_main_ended() {
    let folder = folder::empty("foreign_system");
    fs::write(folder.join("src/main.ast"), SYSTEM).unwrap();
    fs::write(folder.join("src/page.js"), SYSTEM_PAGE).unwrap();
    let output = "now: the clock runs: true\nmain is done\nlater: the clock runs: true\nafter \
                  main: the clock runs: true\n";
    let outcome = run::run_page(&folder);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, output);
    let built = program::asterion(&["build", "--target", "browser", folder.to_str().unwrap()]);
    assert!(built.status.success());
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(node.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(node.stdout).unwrap(), output);
    assert_eq!(node.status.code(), Some(0));
}

const FAILING: &str = r#"import std/console with Console
import std/foreign with IO

extern "js" from "./page.js" {
  fn now(run: kept fn(String) -> Unit does (Console, Fail[String])) -> Unit does IO, Console, Fail[String]
  fn later(run: kept fn(String) -> Unit does (Console, Fail[String])) -> Unit does IO, Console, Fail[String]
}

fn refuse(when: String) -> Unit does Console, Fail[String] {
  defer Console.print_line("deferred ${when}")
  Fail.raise("refused ${when}")
}

fn main() -> Unit does Console, IO, Fail[String] {
  match now(refuse) {
    Ok(_) => Console.print_line("no failure")
    Err(text) => Console.print_line("caught: ${text}")
  }
  later(refuse)?
  Console.print_line("main is done")
}
"#;

const FAILING_PAGE: &str = r#"export const now = (run) => {
  try {
    run("now");
  } finally {
    console.log("JavaScript saw it");
  }
};
export const later = (run) => {
  setTimeout(() => run("later"), 1);
  setTimeout(() => console.log("the next call does nothing", run("again")), 20);
};
"#;

// [FFI-27], [PRG-05], [EXP-32]
#[test]
fn a_failure_in_a_later_call_ends_the_program_as_at_the_end_of_main() {
    let folder = folder::empty("foreign_failing");
    fs::write(folder.join("src/main.ast"), FAILING).unwrap();
    fs::write(folder.join("src/page.js"), FAILING_PAGE).unwrap();
    let output = "deferred now\nJavaScript saw it\ncaught: refused now\nmain is done\ndeferred \
                  later\nthe next call does nothing undefined\n";
    let outcome = run::run_page(&folder);
    assert_eq!(outcome.output, output);
    assert_eq!(outcome.errors, "error: refused later\n");
    assert_eq!(outcome.code, Some(1));
    let built = program::asterion(&["build", "--target", "browser", folder.to_str().unwrap()]);
    assert!(built.status.success());
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(node.stdout).unwrap(), output);
    assert_eq!(
        String::from_utf8(node.stderr).unwrap(),
        "error: refused later\n"
    );
    assert_eq!(node.status.code(), Some(1));
}

const ENDED: &str = r#"import std/console with Console
import std/foreign with IO

effect Counter { fn next() -> i32 }

extern "js" from "./page.js" {
  fn now(run: kept fn(String) -> Unit does (Console, Counter)) -> Unit does IO, Console, Counter
  fn later(run: kept fn(String) -> Unit does (Console, Counter)) -> Unit does IO, Console, Counter
}

fn count(when: String) -> Unit does Console, Counter {
  Console.print_line("${when}: ${Counter.next()}")
}

fn main() -> Unit does Console, IO {
  let mut total = 0
  handle {
    now(count)
    later(count)
  } {
    Counter.next() => {
      total = total + 1
      resume(total)
    }
  }
  Console.print_line("main is done")
}
"#;

const ENDED_PAGE: &str = r#"export const now = (run) => run("now");
export const later = (run) => {
  setTimeout(() => run("later"), 1);
};
"#;

// [FFI-27], [EFF-30]
#[test]
fn a_handler_of_the_program_does_not_answer_a_later_call() {
    let outcome = page::run_with_page("foreign_ended", ENDED, ENDED_PAGE);
    assert_eq!(outcome.output, "now: 1\nmain is done\n");
    let message = "panic: `Counter` has no handler: foreign code called a function after `later` \
                   returned, and the handlers of the program around that call answer only while \
                   it runs\n  src/main.ast:12 in count\n";
    assert_eq!(outcome.errors, message);
    assert_eq!(outcome.code, Some(101));
}

const WAITING: &str = r#"import std/async with Async
import std/time with Duration
import std/console with Console
import std/foreign with IO

extern "js" from "./page.js" {
  fn later(run: kept fn(String) -> Unit does Console) -> Unit does IO, Console
}

fn main() -> Unit does Console, IO, Async {
  later(fn(when) {
    let line = Console.read_line().unwrap_or("nothing")
    Console.print_line("${when}: ${line}")
  })
  Async.sleep(Duration.millis(50))
  Console.print_line("main is done")
}
"#;

// [FFI-27], [EFF-20]
#[test]
fn a_callback_reads_input_while_main_waits() {
    let folder = folder::empty("foreign_waiting");
    fs::write(folder.join("src/main.ast"), WAITING).unwrap();
    fs::write(folder.join("src/page.js"), ENDED_PAGE).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_asterion"));
    let output = command
        .args(["run", "--target", "browser", folder.to_str().unwrap()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    output
        .stdin
        .as_ref()
        .unwrap()
        .write_all(b"hello\n")
        .unwrap();
    let output = output.wait_with_output().unwrap();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "later: hello\nmain is done\n"
    );
}
