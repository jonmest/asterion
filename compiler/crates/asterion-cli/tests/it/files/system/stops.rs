//! Panics and foreign callbacks while the program waits.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread::sleep;
use std::time::Duration as Time;

use super::browser;
use super::deadline::TARGETS;
use crate::files::folder;
use crate::program;

/// Runs a program on both targets, which do the same.
fn run_main(name: &str, source: &str) -> Output {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), source).unwrap();
    let path = folder.to_str().unwrap();
    let [native, browser] =
        TARGETS.map(|target| program::asterion(&["run", "--target", target, path]));
    assert_eq!(native, browser);
    native
}

// [ARC-18]
#[cfg(target_arch = "x86_64")]
#[test]
fn an_older_processor_gets_a_sentence_and_no_code_runs() {
    let folder = folder::empty("older_processor");
    let source = "let start: f64 = first()

fn first() -> f64 { 1.5.floor() }

fn main() -> Unit does Console { print_line(\"${start}\") }

test \"a test\" { assert(start == 1.0) }
";
    fs::write(folder.join("src/main.ast"), source).unwrap();
    let start = |command: &str, without: &str| {
        let mut asterion = Command::new(env!("CARGO_BIN_EXE_asterion"));
        asterion.args([command, "--target", "native"]).arg(&folder);
        asterion.env("ASTERION_WITHOUT", without).output().unwrap()
    };
    for command in ["run", "test"] {
        let output = start(command, "avx2");
        let errors = String::from_utf8(output.stderr).unwrap();
        let said = "error: this program needs a newer processor: of the level x86-64-v3";
        assert!(errors.starts_with(said), "{command}: {errors}");
        assert!(
            errors.contains("does not have avx2\n"),
            "{command}: {errors}"
        );
        assert_eq!(String::from_utf8(output.stdout).unwrap(), "", "{command}");
        assert_eq!(output.status.code(), Some(70), "{command}");
        // Nobody asks for what no compiled code uses.
        assert!(start(command, "avx512f").status.success(), "{command}");
    }
}

fn build_with_page(name: &str, main: &str, page: &str) -> PathBuf {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), main).unwrap();
    fs::write(folder.join("src/native.js"), page).unwrap();
    let built = program::asterion(&["build", "--target", "browser", folder.to_str().unwrap()]);
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    folder
}

fn run_browser(folder: &Path, before: &str, after: &str) -> Output {
    let js = fs::read_to_string(folder.join("dist/main.js")).unwrap();
    let browser = format!("{before}\n{js}\n{after}\n");
    let file = folder.join("dist/browser.mjs");
    fs::write(&file, browser).unwrap();
    Command::new("node").arg(&file).output().unwrap()
}

const DEEP_SYNC: &str = r#"fn deep_defer(n: i32) -> i32 does Console {
  defer {
    if n == 100000000 { print_line("DEFER_RAN_ON_STACK_OVERFLOW") }
  }
  if n == 0 { 0 } else { 1 + deep_defer(n - 1) }
}

fn main() -> Unit does Console {
  defer print_line("MAIN_DEFER_RAN_AFTER_OVERFLOW")
  let _ = deep_defer(100000000)
}
"#;

const DEEP_WAITING: &str = r#"import std/async (Async)
import std/time (Duration)

fn deep_defer(n: i32) -> i32 does Async, Console {
  defer {
    if n == 100000000 {
      print_line("DEFER_RAN_ON_STACK_OVERFLOW")
      Async.sleep(Duration.millis(0))
    }
  }
  if n == 0 { Async.sleep(Duration.millis(1)); 0 } else { 1 + deep_defer(n - 1) }
}

fn main() -> Unit does Async, Console {
  defer {
    Async.sleep(Duration.millis(5))
    print_line("MAIN_DEFER_RAN_AFTER_OVERFLOW")
  }
  let _ = deep_defer(100000000)
}
"#;

// [EXP-33], [EXP-48], [MODE-26]
#[test]
fn stack_overflow_skips_ordinary_defer() {
    let output = run_main("waits_stack_sync", DEEP_SYNC);
    assert_eq!(output.status.code(), Some(101));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "panic: the program ran out of stack: too many calls are inside each other, as when a \
         function calls itself without end\n  \
         src/main.ast:5 in deep_defer\n  \
         ... the same call many more times\n  \
         src/main.ast:10 in main\n"
    );
}

// [EFF-20], [EXP-33], [EXP-48], [MODE-26]
#[test]
fn stack_overflow_skips_waiting_defer() {
    let output = run_main("waits_stack_async", DEEP_WAITING);
    assert_eq!(output.status.code(), Some(101));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "panic: the program ran out of stack: too many calls are inside each other, as when a \
         function calls itself without end\n  \
         src/main.ast:11 in deep_defer\n  \
         ... the same call many more times\n  \
         src/main.ast:19 in main\n"
    );
}

/// Each clause waits for the ones after it, one more of them than can wait.
const MANY_CLAUSES: &str = r#"effect Ask { fn ask(x: i64) -> i64 }

fn count(n: i64) -> i64 does Ask {
  let mut sum: i64 = 0
  for i in 0..n { sum += Ask.ask(i) }
  sum
}

fn main() -> Unit does Console {
  let sum = handle count(5000001) {
    Ask.ask(x) => resume(x) + 1
  }
  print_line("${sum}")
}
"#;

const TOO_MANY_CLAUSES: &str = "panic: `Ask.ask` was called too often: its clause has code after \
    `resume`, which only runs when the code in the `handle` has ended, and a `handle` allows 5000000 such calls. \
    End the clause with its answer in place of `resume`, and collect the result in a `mut` variable before it: \
    `total += x; x`\n  src/main.ast:5 in count\n  src/main.ast:10 in main\n";

// [EFF-12]
#[test]
fn native_only_so_many_clauses_can_wait() {
    let folder = folder::empty("clauses_that_wait");
    fs::write(folder.join("src/main.ast"), MANY_CLAUSES).unwrap();
    let output = program::asterion(&["run", folder.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), TOO_MANY_CLAUSES);
    assert_eq!(output.status.code(), Some(101));
}

/// So many generators need more than a gigabyte, so this gives JavaScript a smaller limit.
// [EFF-12]
#[test]
fn only_so_many_clauses_can_wait_in_javascript() {
    let source = MANY_CLAUSES.replace("5000001", "1001");
    let folder = build_with_page("clauses_that_wait_in_js", &source, "");
    let file = folder.join("dist/main.js");
    let js = fs::read_to_string(&file).unwrap();
    assert_eq!(js.matches("5_000_000").count(), 1);
    fs::write(&file, js.replace("5_000_000", "1_000")).unwrap();
    let output = Command::new("node").arg(&file).output().unwrap();
    let expected = TOO_MANY_CLAUSES.replace("5000000", "1000");
    assert_eq!(String::from_utf8(output.stderr).unwrap(), expected);
    assert_eq!(output.status.code(), Some(101));
}

const LATE_PANIC: &str = r#"import std/async (Async)
import std/time (Duration)
import std/foreign (IO)

extern "js" from "./native.js" {
  fn later(ms: i32, f: kept fn() -> Unit) -> Unit does IO
}

fn main() -> Unit does Async, Console, IO {
  print("buffered:")
  later(5, fn() panic("cb_boom"))
  Async.sleep(Duration.millis(120000))
  print_line("after")
}
"#;

const LATE_PAGE: &str = "export const later = (ms, f) => { setTimeout(f, ms); };\n";

fn run_node_quickly(folder: &Path) -> Output {
    let mut running = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The timers of the program last for minutes, so only a stopped program ends in time.
    for _ in 0..300 {
        if running.try_wait().unwrap().is_some() {
            return running.wait_with_output().unwrap();
        }
        sleep(Time::from_millis(50));
    }
    running.kill().unwrap();
    let output = running.wait_with_output().unwrap();
    panic!(
        "the program did not stop quickly after the panic: {:?}",
        output.status
    );
}

// [EFF-20], [FFI-23], [PRG-05]
#[test]
fn a_foreign_callback_panic_stops_the_sleep_timer() {
    let folder = build_with_page("waits_late_panic", LATE_PANIC, LATE_PAGE);
    let output = run_node_quickly(&folder);
    assert_eq!(output.status.code(), Some(101));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "buffered:");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "panic: cb_boom\n  src/main.ast:11 in a function in main\n"
    );
}

// [EFF-21], [FFI-23], [PRG-05]
#[test]
fn a_foreign_callback_panic_stops_the_timers_of_tasks() {
    let one_sleep = "  Async.sleep(Duration.millis(120000))\n";
    let tasks = "  async.scope(fn(s) {\n    s.spawn(fn() Async.sleep(Duration.millis(120000)))\n    \
                 Async.sleep(Duration.millis(180000))\n  })\n";
    assert!(LATE_PANIC.contains(one_sleep));
    let main = LATE_PANIC.replace(one_sleep, tasks);
    let folder = build_with_page("waits_late_panic_tasks", &main, LATE_PAGE);
    let output = run_node_quickly(&folder);
    assert_eq!(output.status.code(), Some(101));
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "buffered:");
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "panic: cb_boom\n  src/main.ast:11 in a function in main\n"
    );
}

const BROWSER_LATE: &str = r"const errors = [];
const logs = [];
const saved = globalThis.process;
globalThis.process = undefined;
console.log = (line) => logs.push(line);
console.error = (line) => errors.push(line);
";

// [EFF-20], [FFI-23], [PRG-05], [PRG-11]
#[test]
fn a_foreign_callback_panic_flushes_output_in_a_browser() {
    let folder = build_with_page("waits_browser_panic", LATE_PANIC, LATE_PAGE);
    let ran = run_browser(&folder, BROWSER_LATE, &browser::capture(2));
    assert_eq!(String::from_utf8(ran.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(ran.stdout).unwrap(),
        "buffered:::panic: cb_boom\n  src/main.ast:11"
    );
}

const THROW_WAIT: &str = r#"import std/async (Async)
import std/time (Duration)
import std/foreign (IO)

extern "js" from "./native.js" {
  fn throw_js() -> Unit does IO
}

fn main() -> Unit does Async, Console, IO {
  print("before:")
  Async.sleep(Duration.millis(5))
  throw_js()
}
"#;

const THROW_SYNC: &str = r#"import std/foreign (IO)

extern "js" from "./native.js" {
  fn throw_js() -> Unit does IO
}

fn main() -> Unit does Console, IO {
  print("before:")
  throw_js()
}
"#;

const THROW_PAGE: &str = "export const throw_js = () => { throw new Error(\"foreign boom\"); };\n";

const BROWSER_THROW: &str = r#"const logs = [];
const saved = globalThis.process;
globalThis.process = undefined;
console.log = (line) => logs.push(line);
saved.on("uncaughtException", (error) => {
  saved.stdout.write("logs=" + logs.join("|") + ";error=" + error.message);
  saved.exitCode = 1;
});
"#;

// [EFF-20], [FFI-23], [PRG-05], [PRG-11]
#[test]
fn an_uncaught_foreign_error_flushes_output_in_a_browser() {
    for (name, source) in [("sync", THROW_SYNC), ("waiting", THROW_WAIT)] {
        let folder = build_with_page(&format!("waits_throw_{name}"), source, THROW_PAGE);
        let ran = run_browser(&folder, BROWSER_THROW, "");
        assert_eq!(String::from_utf8(ran.stderr).unwrap(), "", "{name}");
        assert_eq!(
            String::from_utf8(ran.stdout).unwrap(),
            "logs=before:;error=foreign boom",
            "{name}"
        );
    }
}

const WAITS: &str = r#"import std/async (Async)
import std/time (Duration)

fn main() {
  print_line("begins")
  Async.sleep(Duration.millis(1))
  with scope = async.scope
  scope.spawn { Async.sleep(Duration.millis(1)) }
}
"#;

// [EXP-48], [PRG-05]
#[test]
fn a_program_says_what_the_system_does_not_give_it() {
    let folder = folder::empty("stops_without_room");
    fs::write(folder.join("src/main.ast"), WAITS).unwrap();
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
    assert!(built.status.success());
    let program = folder.join("dist/main");
    let under = |limit: &str| {
        let line = format!("ulimit {limit}; exec {}", program.display());
        let ran = Command::new("sh").args(["-c", &line]).output().unwrap();
        let said = String::from_utf8(ran.stderr).unwrap();
        (
            ran.status.code(),
            said.lines().next().unwrap_or("").to_owned(),
        )
    };
    let (code, said) = under("-v 400000");
    let expected = "error: the system did not start the main thread, which needs 1 GiB of \
                    addresses for its stack: is there a limit, such as `ulimit -v`?: ";
    assert!(code == Some(70) && said.starts_with(expected), "{said}");
    let (code, said) = under("-n 5");
    let expected = "panic: the threads for tasks could not start: ";
    assert!(code == Some(101) && said.starts_with(expected), "{said}");
}
