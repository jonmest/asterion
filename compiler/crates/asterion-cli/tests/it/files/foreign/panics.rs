//! Panics that JavaScript cannot catch.

use std::fs;

use crate::files::folder;
use crate::files::foreign::page;
use crate::files::run;
use crate::program;

const LATER: &str = r#"import std/foreign (IO)

extern "js" from "./page.js" {
  fn later(run: kept fn(i32) -> Unit does ()) -> Unit does IO
}

fn check(number: i32) -> Unit {
  assert(number < 2)
}

fn main() -> Unit does Console, IO {
  later(check)
  print_line("main is done")
}
"#;

const TIMERS: &str = r#"export const later = (run) => {
  setTimeout(() => console.log("first", run(1)), 0);
  setTimeout(() => console.log("second", run(2)), 1);
  setTimeout(() => console.log("third", run(1)), 2);
  setTimeout(() => console.log("fourth", run("no")), 3);
};
"#;

// [FFI-23], [PRG-05]
#[test]
fn a_panic_in_a_function_that_javascript_calls_later_ends_the_program() {
    let outcome = page::run_with_page("foreign_later", LATER, TIMERS);
    let output = "main is done\nfirst undefined\nsecond undefined\nthird undefined\nfourth \
                  undefined\n";
    assert_eq!(outcome.output, output);
    let errors = "panic: an assertion failed\n  \
                  src/main.ast:8: assert(number < 2)\n    \
                  left:  2\n    \
                  right: 2\n  \
                  src/main.ast:8 in check\n";
    assert_eq!(outcome.errors, errors);
    assert_eq!(outcome.code, Some(101));
}

const CAUGHT: &str = r#"extern "js" from "./page.js" {
  fn swallow(run: fn() -> Unit) -> i32 does ()
}

fn main() -> Unit does Console {
  print_line("${swallow(fn() assert(false))}")
}
"#;

// [FFI-23], [PRG-05]
#[test]
fn javascript_cannot_catch_a_panic() {
    let page = "export const swallow = (run) => {\n  try {\n    run();\n  } catch {}\n  return \
                42;\n};\n";
    let outcome = page::run_with_page("foreign_caught", CAUGHT, page);
    assert_eq!(outcome.output, "");
    assert_eq!(
        outcome.errors,
        "panic: foreign code caught a panic and continued, which it must not do\n  src/main.ast:6 \
         in main\n"
    );
    assert_eq!(outcome.code, Some(101));
}

const CAUGHT_DEEP: &str = r#"type Point = { x: i32 }

extern "js" from "./page.js" {
  fn swallow(run: fn() -> Unit) -> i32 does ()
  fn hidden(run: fn() -> Unit) -> Point does ()
}

fn deep(number: i32) -> i32 { 1 + deep(number) }

fn main() -> Unit does Console {
  print_line("${swallow(fn() { let _ = deep(0) })}")
}

test "in a field" {
  assert(hidden(fn() assert(false)).x == 1)
}
"#;

// [FFI-23], [PRG-05]
#[test]
fn javascript_cannot_catch_a_panic_in_other_ways() {
    let page = "export const swallow = (run) => {\n  try {\n    run();\n  } catch {}\n  return \
                42;\n};\nexport const hidden = (run) => ({\n  get x() {\n    return \
                swallow(run) - 41;\n  },\n});\n";
    let folder = folder::empty("foreign_caught_deep");
    fs::write(folder.join("src/main.ast"), CAUGHT_DEEP).unwrap();
    fs::write(folder.join("src/page.js"), page).unwrap();
    let outcome = run::run_page(&folder);
    assert_eq!(outcome.output, "");
    let message = "panic: foreign code caught a panic and continued, which it must not do\n  \
                   src/main.ast:11 in main\n";
    assert_eq!(outcome.errors, message);
    assert_eq!(outcome.code, Some(101));
    let tested = program::asterion(&["test", "--target", "browser", folder.to_str().unwrap()]);
    let expected = "failed main: in a field: foreign code caught a panic and continued, which it \
                    must not do\n  \
                    src/main.ast:15 in test \"in a field\"\n\
                    0 of 1 tests passed\n";
    assert_eq!(String::from_utf8(tested.stdout).unwrap(), expected);
}

const DEEP: &str = r#"import std/foreign (IO)

extern "js" from "./page.js" {
  fn later[T](value: T, run: kept fn(T, Unit) -> T) -> Unit does IO
}

fn deep(number: i32) -> i32 { 1 + deep(number) }

fn main() -> Unit does IO {
  later(1, fn(number, _) number)
  let _ = deep(0)
}
"#;

// [FFI-23], [PRG-05]
#[test]
fn nothing_runs_after_the_stack_ran_out() {
    let page = "export const later = (value, run) => {\n  setTimeout(() => console.log(\"ran\", \
                run(value, undefined)), 0);\n};\n";
    let outcome = page::run_with_page("foreign_deep", DEEP, page);
    assert_eq!(outcome.output, "ran undefined\n");
    assert_eq!(
        outcome.errors,
        "panic: the program ran out of stack: too many calls are inside each other, as when a \
         function calls itself without end\n  \
         src/main.ast:7 in deep\n  \
         ... the same call many more times\n  \
         src/main.ast:11 in main\n"
    );
    assert_eq!(outcome.code, Some(101));
}

const PASSED: &str = r#"extern "js" from "./page.js" {
  fn twice[T](value: T, change: fn(T) -> T) -> T does ()
  fn with_unit(run: fn(Unit) -> Unit) -> Unit does ()
}

fn main() -> Unit does Console {
  print_line("${twice(1, fn(number) number + 1)}")
  with_unit(fn(_) ())
}
"#;

// [FFI-23]
#[test]
fn values_that_are_passed_on_are_not_checked() {
    let page = "export const twice = (value, change) => change(change(value));\nexport const \
                with_unit = (run) => run(null);\n";
    let outcome = page::run_with_page("foreign_passed", PASSED, page);
    assert_eq!(outcome.output, "3\n");
    let message = "panic: the foreign function `with_unit` called a function with a value that \
                   is not `Unit`\n  src/main.ast:8 in main\n";
    assert_eq!(outcome.errors, message);
}
