//! Timers, promises, and callbacks that wait.

use std::fs;

use crate::files::folder;
use crate::files::foreign::page;
use crate::program;

const TIMED: &str = r#"extern "js" from "./page.js" {
  fn later(time: i32, run: kept fn() -> Unit) -> Unit does ()
}

test "a timer of the test fails" {
  later(30, fn() assert(false))
}

test "the next test has its own timers" {
  later(1, fn() assert(true))
}

test "nothing runs after a panic" {
  later(1, fn() assert(false))
  later(5, fn() assert(1 / 0 == 1))
  assert(false)
}
"#;

// [MOD-23], [FFI-23]
#[test]
fn a_test_waits_for_its_timers() {
    let folder = folder::empty("foreign_timed");
    fs::write(folder.join("src/main.ast"), TIMED).unwrap();
    let page = "export const later = (time, run) => {\n  setTimeout(run, time);\n};\n";
    fs::write(folder.join("src/page.js"), page).unwrap();
    let output = program::asterion(&["test", "--target", "browser", folder.to_str().unwrap()]);
    let expected = "failed main: a timer of the test fails: an assertion does not hold\n  \
                    src/main.ast:6: assert(false)\n  src/main.ast:6 in a function in test \"a timer of the \
                    test fails\"\nok main: the next test has its own timers\n\
                    failed main: nothing runs after a panic: an assertion does not hold\n  \
                    src/main.ast:16: assert(false)\n  src/main.ast:16 in test \"nothing runs after a \
                    panic\"\n1 of 3 tests passed\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    assert_eq!(output.status.code(), Some(1));
}

const AWAITED: &str = r#"extern "js" from "./page.js" {
  fn soon(run: kept fn() -> Unit) -> Unit does ()
}

test "a function that waits for a promise fails" {
  soon(fn() assert(false))
}

test "the next test passes" {
  assert(true)
}
"#;

// [MOD-23], [FFI-23]
#[test]
fn a_test_waits_for_promises_that_are_ready() {
    let folder = folder::empty("foreign_awaited");
    fs::write(folder.join("src/main.ast"), AWAITED).unwrap();
    let page = "export const soon = async (run) => {\n  await null;\n  await null;\n  await \
                null;\n  run();\n};\n";
    fs::write(folder.join("src/page.js"), page).unwrap();
    let output = program::asterion(&["test", "--target", "browser", folder.to_str().unwrap()]);
    let expected = "failed main: a function that waits for a promise fails: an assertion does \
                    not hold\n  src/main.ast:6: assert(false)\n  src/main.ast:6 in a function in \
                    test \"a function that waits for a promise fails\"\nok main: the next test passes\n1 \
                    of 2 tests passed\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

const REPEATED: &str = r#"extern "js" from "./page.js" {
  fn repeat(run: kept fn() -> Unit) -> Unit does ()
}

test "a timer that repeats" {
  repeat(fn() assert(true))
}

test "the next test runs" {
  assert(true)
}
"#;

// [MOD-23]
#[test]
fn a_test_with_timers_that_never_end_fails() {
    let folder = folder::empty("foreign_repeated");
    fs::write(folder.join("src/main.ast"), REPEATED).unwrap();
    let page = "export const repeat = (run) => {\n  setInterval(run, 10);\n};\n";
    fs::write(folder.join("src/page.js"), page).unwrap();
    let output = program::asterion(&["test", "--target", "browser", folder.to_str().unwrap()]);
    let expected = "failed main: a timer that repeats: its timers did not end after 5 seconds\nok \
                    main: the next test runs\n1 of 2 tests passed\n";
    let results = String::from_utf8(output.stdout).unwrap();
    assert_eq!(program::without_times(&results), expected);
    assert_eq!(output.status.code(), Some(1));
}

// [FFI-22], [FFI-27], [EFF-20]
#[test]
fn foreign_functions_cannot_take_callbacks_that_wait() {
    let main = r#"import std/async with Async
import std/clock with Duration
import std/console with Console
import std/foreign with IO

type Holder = { run: fn() -> Unit does Async }

extern "js" from "./page.js" {
  fn take_async(f: fn() -> Unit does Async) -> Unit does IO
  fn take_poly[E](f: fn() -> Unit does E) -> Unit does IO
  fn take_holder(h: Holder) -> Unit does IO
  fn take_maker(f: fn() -> fn() -> Unit does Async) -> Unit does IO
  fn take_pure(f: fn() -> Unit) -> Unit does IO
  fn returns_async() -> Unit does Async
  fn prints() -> Unit does Console
}

fn wait() -> Unit does Async { Async.sleep(Duration.millis(1)) }

fn main() -> Unit does IO { take_pure(wait) }
"#;
    let outcome = page::run_with_page("foreign_async", main, "");
    assert_eq!(outcome.code, Some(1));
    let waits = "error[FFI-27]: foreign code cannot call a function that waits, because the \
                 function would go on after foreign code got its result, outside of every \
                 `async.scope`";
    assert_eq!(
        outcome.errors.matches(waits).count(),
        3,
        "{}",
        outcome.errors
    );
    let not_in_row = "error[FFI-27]: foreign code can call this function while the function that \
                      gets it runs, so the row of that function needs every effect of this one";
    assert_eq!(
        outcome.errors.matches(not_in_row).count(),
        1,
        "{}",
        outcome.errors
    );
    assert!(
        outcome.errors.contains(
            "error[FFI-22]: a foreign function can have only the effects `IO` and `Async`"
        ),
        "{}",
        outcome.errors
    );
    assert!(
        outcome
            .errors
            .contains("`f` of `take_pure` can use the effect `Async`, which is not allowed here"),
        "{}",
        outcome.errors
    );
}
