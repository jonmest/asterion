//! Values that come from JavaScript.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

use crate::files::folder;
use crate::files::run::{Outcome, run};
use crate::program;

/// Runs a program with the module `main` and the JavaScript file `page.js` next to it.
fn run_with_page(name: &str, main: &str, page: &str) -> Outcome {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), main).unwrap();
    fs::write(folder.join("src/page.js"), page).unwrap();
    run(&folder)
}

const RESULTS: &str = r#"import std/console with Console
import std/foreign with IO

type Point = { x: i32, inside: Inside[String] }

type Inside[T] = { all: Array[T] }

extern "js" from "./page.js" {
  fn number() -> i32 does ()
  fn zero() -> i32 does ()
  fn big() -> u64 does ()
  fn text() -> String does ()
  fn flag() -> Bool does ()
  fn half() -> f32 does ()
  fn not_a_number() -> f64 does ()
  fn letter() -> Char does ()
  fn numbers() -> Array[Array[i8]] does ()
  fn point() -> Point does ()
  fn same[T](value: T) -> T does ()
  fn nothing() -> Unit does IO
}

fn main() -> Unit does Console, IO {
  Console.print_line("${number()} ${zero()} ${big()} ${text()} ${flag()} ${half()} ${letter()}")
  let found = point()
  let rows = numbers()
  Console.print_line("${rows.len()} ${rows[1][0]} ${found.x} ${found.inside.all[0]} ${same("kept")}")
  Console.print_line("${not_a_number() == not_a_number()}")
  nothing()
}
"#;

const PAGE: &str = r#"export const number = () => -7;
export const zero = () => -0;
export const big = () => 18446744073709551615n;
export const text = () => "text";
export const flag = () => true;
export const half = () => 0.5;
export const not_a_number = () => NaN;
export const letter = () => "😀";
export const numbers = () => [[1, 2], [-128]];
export const point = () => ({ x: 1, inside: { all: ["in"] }, more: 1 });
export const same = (value) => value;
export const nothing = () => 5;
"#;

// [FFI-23]
#[test]
fn results_of_javascript_are_values() {
    let outcome = run_with_page("foreign_results", RESULTS, PAGE);
    assert_eq!(outcome.errors, "");
    let expected = "-7 0 18446744073709551615 text true 0.5 😀\n2 -128 1 in kept\ntrue\n";
    assert_eq!(outcome.output, expected);
}

// [FFI-03]
#[test]
fn a_foreign_function_with_no_effects_is_pure() {
    let main = "extern \"js\" from \"./page.js\" {\n  fn twice(n: i32) -> i32 does ()\n}\n\n\
                fn pure(n: i32) -> i32 { twice(n) }\n\n\
                fn main() -> Unit { assert(pure(2) == 4) }\n";
    let page = "export const twice = (n) => n * 2;\n";
    let outcome = run_with_page("foreign_pure", main, page);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "");
    assert_eq!(outcome.code, Some(0));
}

/// A type, a value of JavaScript that does not have it, and the type that the message names.
const WRONG: [(&str, &str, &str); 34] = [
    ("Char", "\"\\ud800\"", "`Char`"),
    ("f32", "1e300", "`f32`"),
    ("Array[i32]", "({ length: 1, 0: 1 })", "`Array`"),
    ("Array[i32]", "[1, , 3].slice(1, 2)", "`Array`"),
    ("Array[Unit]", "[1]", "`Unit`"),
    ("Point", "Object.create({ x: 1, name: \"a\" })", "a record"),
    ("Point", "({ x: 1 })", "a record"),
    ("Boxed[Boxed[i32]]", "({ value: { value: 1.5 } })", "`i32`"),
    ("Boxed[Unit]", "({})", "a record"),
    (
        "Boxed[Array[Point]]",
        "({ value: [{ x: 1, name: null }] })",
        "`String`",
    ),
    ("i32", "3.7", "`i32`"),
    ("i32", "\"1\"", "`i32`"),
    ("i32", "2147483648", "`i32`"),
    ("i32", "1n", "`i32`"),
    ("i32", "undefined", "`i32`"),
    ("u8", "-1", "`u8`"),
    ("usize", "2 ** 60", "`usize`"),
    ("i64", "1", "`i64`"),
    ("i64", "9223372036854775808n", "`i64`"),
    ("f64", "\"x\"", "`f64`"),
    ("f64", "1n", "`f64`"),
    ("f32", "0.1", "`f32`"),
    ("Bool", "1", "`Bool`"),
    ("String", "5", "`String`"),
    ("String", "\"\\ud800\"", "`String`"),
    ("Char", "\"ab\"", "`Char`"),
    ("Char", "\"\"", "`Char`"),
    ("Array[i32]", "\"no\"", "`Array`"),
    ("Array[i32]", "[1, \"x\"]", "`i32`"),
    ("Array[i32]", "[1, , 3]", "`Array`"),
    ("Point", "null", "a record"),
    ("Point", "[1]", "a record"),
    ("Point", "({})", "a record"),
    ("Point", "({ x: 1, name: 2 })", "`String`"),
];

// [FFI-23]
#[test]
fn a_wrong_result_of_javascript_is_a_panic() {
    for (position, (ty, value, named)) in WRONG.iter().enumerate() {
        let main = format!(
            "type Point = {{ x: i32, name: String }}\n\ntype Boxed[T] = {{ value: T }}\n\nextern \"js\" from \"./page.js\" {{\n  fn \
             value() -> {ty} does ()\n}}\n\nfn main() -> Unit {{ let _ = value() }}\n"
        );
        let page = format!("export const value = () => {value};\n");
        let outcome = run_with_page(&format!("foreign_wrong_{position}"), &main, &page);
        let message =
            format!("panic: the foreign function `value` returned a value that is not {named}\n");
        assert_eq!(outcome.errors, message, "{ty} from {value}");
        assert_eq!((outcome.output.as_str(), outcome.code), ("", Some(101)));
    }
}

const CALLED: &str = r#"import std/console with Console

type Event = { key: String, count: i32 }

extern "js" from "./page.js" {
  fn each[T](first: T, change: fn(T, Event) -> T, show: fn(T) -> String) -> String does ()
  fn wrong(change: fn(i32) -> i32) -> i32 does ()
}

fn main() -> Unit does Console {
  Console.print_line(each(1, fn(sum, event) sum + event.count, fn(sum) "${sum}"))
  Console.print_line("${wrong(fn(number) number)}")
}
"#;

const CALLING: &str = r#"export const each = (first, change, show) =>
  show(change(change(first, { key: "ab", count: 10 }), { key: "", count: 100 }));
export const wrong = (change) => change("1");
"#;

// [FFI-23]
#[test]
fn what_javascript_passes_to_a_function_is_checked() {
    let outcome = run_with_page("foreign_called", CALLED, CALLING);
    assert_eq!(outcome.output, "111\n");
    let message = "panic: the foreign function `wrong` called a function with a value that is not \
                   `i32`\n";
    assert_eq!(
        (outcome.errors.as_str(), outcome.code),
        (message, Some(101))
    );
}

const KEPT: &str = r#"import std/console with Console

type Boxed[T] = { value: T }

opaque type Secret = { __proto__: i32, tag: String }

extern "js" from "./page.js" {
  fn rows() -> Boxed[Array[Boxed[f32]]] does ()
  fn change() -> Unit does ()
  fn secret() -> Secret does ()
  fn unit() -> Boxed[Unit] does ()
}

fn main() -> Unit does Console {
  let found = rows()
  change()
  let hidden = secret()
  let nothing = unit()
  Console.print_line("${found.value.len()} ${found.value[0].value > 1.0} ${found.value[2].value == 0.0}")
  Console.print_line("${hidden.__proto__} ${hidden.tag} ${nothing.value == ()}")
}
"#;

const CHANGING: &str = r#"const all = { value: [{ value: Infinity }, { value: NaN }, { value: -0 }] };
export const rows = () => all;
export const change = () => {
  all.value[0].value = "changed";
  all.value.push(1);
  all.value = null;
};
export const secret = () => JSON.parse('{ "__proto__": 7, "tag": "t" }');
export const unit = () => ({ value: undefined });
"#;

// [FFI-23], [MOD-14]
#[test]
fn javascript_cannot_change_a_value_later() {
    let outcome = run_with_page("foreign_kept", KEPT, CHANGING);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "3 true true\n7 t true\n");
}

const LATER: &str = r#"import std/console with Console
import std/foreign with IO

extern "js" from "./page.js" {
  fn later(run: kept fn(i32) -> Unit does ()) -> Unit does IO
}

fn check(number: i32) -> Unit {
  assert(number < 2)
}

fn main() -> Unit does Console, IO {
  later(check)
  Console.print_line("main is done")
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
    let outcome = run_with_page("foreign_later", LATER, TIMERS);
    let output = "main is done\nfirst undefined\nsecond undefined\nthird undefined\nfourth \
                  undefined\n";
    assert_eq!(outcome.output, output);
    assert_eq!(outcome.errors, "panic: an assertion does not hold\n");
    assert_eq!(outcome.code, Some(101));
}

const CAUGHT: &str = r#"import std/console with Console

extern "js" from "./page.js" {
  fn swallow(run: fn() -> Unit) -> i32 does ()
}

fn main() -> Unit does Console {
  Console.print_line("${swallow(fn() assert(false))}")
}
"#;

// [FFI-23], [PRG-05]
#[test]
fn javascript_cannot_catch_a_panic() {
    let page = "export const swallow = (run) => {\n  try {\n    run();\n  } catch {}\n  return \
                42;\n};\n";
    let outcome = run_with_page("foreign_caught", CAUGHT, page);
    assert_eq!(outcome.output, "");
    assert_eq!(
        outcome.errors,
        "panic: foreign code went on after a panic\n"
    );
    assert_eq!(outcome.code, Some(101));
}

const CAUGHT_DEEP: &str = r#"import std/console with Console

type Point = { x: i32 }

extern "js" from "./page.js" {
  fn swallow(run: fn() -> Unit) -> i32 does ()
  fn hidden(run: fn() -> Unit) -> Point does ()
}

fn deep(number: i32) -> i32 { 1 + deep(number) }

fn main() -> Unit does Console {
  Console.print_line("${swallow(fn() { let _ = deep(0) })}")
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
    let outcome = run(&folder);
    assert_eq!(outcome.output, "");
    let message = "panic: foreign code went on after a panic\n";
    assert_eq!(outcome.errors, message);
    assert_eq!(outcome.code, Some(101));
    let tested = program::asterion(&["test", folder.to_str().unwrap()]);
    let expected = "failed main: in a field: foreign code went on after a panic\n0 of 1 tests \
                    passed\n";
    assert_eq!(String::from_utf8(tested.stdout).unwrap(), expected);
}

const DEEP: &str = r#"import std/foreign with IO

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
    let outcome = run_with_page("foreign_deep", DEEP, page);
    assert_eq!(outcome.output, "ran undefined\n");
    assert_eq!(outcome.errors, "panic: the program ran out of stack\n");
    assert_eq!(outcome.code, Some(101));
}

const PASSED: &str = r#"import std/console with Console

extern "js" from "./page.js" {
  fn twice[T](value: T, change: fn(T) -> T) -> T does ()
  fn with_unit(run: fn(Unit) -> Unit) -> Unit does ()
}

fn main() -> Unit does Console {
  Console.print_line("${twice(1, fn(number) number + 1)}")
  with_unit(fn(_) ())
}
"#;

// [FFI-23]
#[test]
fn values_that_are_passed_on_are_not_checked() {
    let page = "export const twice = (value, change) => change(change(value));\nexport const \
                with_unit = (run) => run(null);\n";
    let outcome = run_with_page("foreign_passed", PASSED, page);
    assert_eq!(outcome.output, "3\n");
    let message = "panic: the foreign function `with_unit` called a function with a value that \
                   is not `Unit`\n";
    assert_eq!(outcome.errors, message);
}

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
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    let expected = "failed main: a timer of the test fails: an assertion does not hold\nok main: \
                    the next test has its own timers\nfailed main: nothing runs after a panic: an \
                    assertion does not hold\n1 of 3 tests passed\n";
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
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    let expected = "failed main: a function that waits for a promise fails: an assertion does \
                    not hold\nok main: the next test passes\n1 of 2 tests passed\n";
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
    let output = program::asterion(&["test", folder.to_str().unwrap()]);
    let expected = "failed main: a timer that repeats: its timers did not end after 5 seconds\nok \
                    main: the next test runs\n1 of 2 tests passed\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    assert_eq!(output.status.code(), Some(1));
}

// [MOD-16]
#[test]
fn an_opaque_type_around_one_type_is_that_type_when_the_program_runs() {
    let main = r#"import std/console with Console

opaque type Email = String

opaque type Id = i32

extern "js" from "./page.js" {
  fn kind[T](value: T) -> String does ()
}

fn main() -> Unit does Console {
  Console.print_line("${kind(Email("a@b.c"))} ${kind("a@b.c")} ${kind(Id(1))} ${kind(1)}")
}
"#;
    let page = "export const kind = (value) => typeof value + ' ' + String(value);\n";
    let outcome = run_with_page("opaque_is_the_type_inside", main, page);
    assert_eq!(
        outcome.output,
        "string a@b.c string a@b.c number 1 number 1\n"
    );
}

// [FFI-22], [FFI-27], [EFF-20]
#[test]
fn foreign_functions_cannot_take_callbacks_that_wait() {
    let main = r#"import std/async with Async
import std/clock with Duration
import std/foreign with IO

type Holder = { run: fn() -> Unit does Async }

extern "js" from "./page.js" {
  fn take_async(f: fn() -> Unit does Async) -> Unit does IO
  fn take_poly[E](f: fn() -> Unit does E) -> Unit does IO
  fn take_holder(h: Holder) -> Unit does IO
  fn take_maker(f: fn() -> fn() -> Unit does Async) -> Unit does IO
  fn take_pure(f: fn() -> Unit) -> Unit does IO
  fn returns_async() -> Unit does Async
}

fn wait() -> Unit does Async { Async.sleep(Duration.millis(1)) }

fn main() -> Unit does IO { take_pure(wait) }
"#;
    let outcome = run_with_page("foreign_async", main, "");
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
        outcome
            .errors
            .contains("error[FFI-22]: a foreign function can have only the effect `IO`"),
        "{}",
        outcome.errors
    );
    assert!(
        outcome.errors.contains(
            "`f` of `take_pure` should be `fn() -> Unit`, but is `fn() -> Unit does Async`"
        ),
        "{}",
        outcome.errors
    );
}

const SHAPES: &str = r#"import std/console with Console
import std/foreign with IO

type Shape = | Dot | Circle(f64) | Box { width: f64, height: f64 }

type Tree = { name: String, children: Array[Tree] }

type Node = { value: i32, next: Option[Node] }

type Handlers = { on_shape: fn(Shape) -> String, on_pair: fn((i32, String)) -> Option[i32] }

extern "js" from "./page.js" {
  fn pair() -> (i32, String) does ()
  fn maybe(which: i32) -> Option[i32] does ()
  fn parsed(text: String) -> Result[i32, String] does ()
  fn shapes() -> Array[Shape] does ()
  fn tree() -> Tree does ()
  fn chain(length: i32) -> Node does ()
  fn adder(by: i32) -> fn(i32, Option[i32]) -> i32 does () does ()
  fn counter() -> fn() -> i32 does IO does ()
  fn show[T](value: T) -> String does ()
  fn shown(pair: (i32, Option[String]), shape: Shape, missing: Option[Shape]) -> String does ()
  fn call(handlers: Handlers) -> String does ()
  fn swap(change: fn((i32, Option[String])) -> Option[(String, i32)]) -> String does ()
}

fn describe(shape: Shape) -> String {
  match shape {
    Dot => "dot",
    Circle(radius) => "circle ${radius}",
    Box { width, height } => "box ${width} ${height}",
  }
}

fn size(tree: Tree) -> i32 {
  let mut count = 1
  for child in tree.children {
    count = count + size(child)
  }
  count
}

fn length(node: Node) -> i32 {
  let mut count = 0
  let mut next = Some(node)
  let mut going = true
  while going {
    match next {
      Some(inside) => {
        count = count + 1
        next = inside.next
      }
      None => {
        going = false
      }
    }
  }
  count
}

fn text(found: Option[i32]) -> String {
  match found {
    Some(value) => "Some(${value})",
    None => "None",
  }
}

fn outcome(found: Result[i32, String]) -> String {
  match found {
    Ok(value) => "Ok(${value})",
    Err(problem) => "Err(${problem})",
  }
}

fn on_pair(pair: (i32, String)) -> Option[i32] {
  let (number, name) = pair
  if name == "none" { None } else { Some(number * 2) }
}

fn swapped(pair: (i32, Option[String])) -> Option[(String, i32)] {
  let (number, name) = pair
  match name {
    Some(name) => Some((name, number)),
    None => None,
  }
}

fn main() -> Unit does Console, IO {
  let (number, name) = pair()
  Console.print_line("${number} ${name} ${text(maybe(0))} ${text(maybe(1))} ${text(maybe(2))}")
  Console.print_line("${outcome(parsed("12"))} ${outcome(parsed("x"))}")
  let mut all = ""
  for shape in shapes() {
    all = "${all}${describe(shape)};"
  }
  Console.print_line(all)
  Console.print_line("${size(tree())} ${length(chain(100000))}")
  let add = adder(10)
  let next = counter()
  Console.print_line("${add(1, Some(2))} ${add(1, None)} ${next()} ${next()}")
  let none: Option[i32] = None
  Console.print_line(show((Some(1), none, Circle(2.0), Box { width: 1.0, height: 2.0 })))
  Console.print_line(shown((1, Some("a")), Dot, None))
  Console.print_line(call(Handlers { on_shape: describe, on_pair }))
  Console.print_line(swap(swapped))
}

test "values cross in tests too" {
  let (number, _) = pair()
  assert(number == 1)
  assert(length(chain(1000)) == 1000)
  assert(adder(1)(1, None) == 2)
}
"#;

const SHAPES_PAGE: &str = r#"export const pair = () => [1, "one"];
export const maybe = (which) => [null, undefined, 5][which];
export const parsed = (text) =>
  Number.isNaN(Number(text)) ? { tag: "Err", _0: `not a number: ${text}` } : { tag: "Ok", _0: Number(text) };
export const shapes = () => [{ tag: "Dot" }, { tag: "Circle", _0: 1.5 }, { tag: "Box", width: 2, height: 3 }];
export const tree = () => ({ name: "a", children: [{ name: "b", children: [] }, { name: "c", children: [{ name: "d", children: [] }] }] });
export const chain = (length) => {
  let node = { value: 0, next: null };
  for (let position = 1; position < length; position += 1) node = { value: position, next: node };
  return node;
};
export const adder = (by) => (number, more) => number + by + (more ?? 0);
export const counter = () => {
  let count = 0;
  return () => (count += 1);
};
export const show = (value) => JSON.stringify(value);
export const shown = (pair, shape, missing) => JSON.stringify([pair, shape, missing]);
export const call = (handlers) =>
  `${handlers.on_shape({ tag: "Circle", _0: 3 })} ${handlers.on_pair([4, "x"])} ${handlers.on_pair([4, "none"])}`;
export const swap = (change) => JSON.stringify([change([1, "a"]), change([2, null])]);
"#;

const SHAPES_OUTPUT: &str = "1 one None None Some(5)\nOk(12) Err(not a number: x)\ndot;circle \
                             1.5;box 2.0 3.0;\n4 100000\n13 11 1 2\n[{\"tag\":\"Some\",\"_0\":1},{\"tag\
                             \":\"None\"},{\"tag\":\"Circle\",\"_0\":2},{\"tag\":\"Box\",\"width\":1,\
                             \"height\":2}]\n[[1,\"a\"],{\"tag\":\"Dot\"},null]\ncircle 3.0 8 \
                             null\n[[\"a\",1],null]\n";

// [FFI-23]
#[test]
fn tuples_variants_and_functions_cross_to_javascript_and_back() {
    let folder = folder::empty("foreign_shapes");
    fs::write(folder.join("src/main.ast"), SHAPES).unwrap();
    fs::write(folder.join("src/page.js"), SHAPES_PAGE).unwrap();
    let outcome = run(&folder);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, SHAPES_OUTPUT);
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
    assert!(built.status.success());
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(node.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(node.stdout).unwrap(), SHAPES_OUTPUT);
    let tested = program::asterion(&["test", folder.to_str().unwrap()]);
    let expected = "ok main: values cross in tests too\n1 of 1 tests passed\n";
    assert_eq!(String::from_utf8(tested.stdout).unwrap(), expected);
}

/// A type, a value of JavaScript that does not have it, and the type that the message names.
const WRONG_SHAPES: [(&str, &str, &str); 18] = [
    ("(i32, String)", "[1]", "a tuple, an array of 2 values"),
    (
        "(i32, String)",
        "[1, \"a\", 2]",
        "a tuple, an array of 2 values",
    ),
    (
        "(i32, String)",
        "({ 0: 1, 1: \"a\", length: 2 })",
        "a tuple, an array of 2 values",
    ),
    ("(i32, String)", "[1, 2]", "`String`"),
    ("Option[i32]", "\"1\"", "`i32`"),
    ("Array[Option[i32]]", "[1, null, 1.5]", "`i32`"),
    (
        "Result[i32, String]",
        "1",
        "an object with the `tag` \"Ok\" or \"Err\", for `Result`",
    ),
    (
        "Result[i32, String]",
        "({ tag: \"Maybe\" })",
        "an object with the `tag` \"Ok\" or \"Err\", for `Result`",
    ),
    (
        "Result[i32, String]",
        "({ tag: \"Ok\" })",
        "an object with the `tag` \"Ok\" or \"Err\", for `Result`",
    ),
    (
        "Result[i32, String]",
        "({ tag: \"Ok\", _0: \"1\" })",
        "`i32`",
    ),
    (
        "Result[i32, String]",
        "Object.create({ tag: \"Ok\", _0: 1 })",
        "an object with the `tag` \"Ok\" or \"Err\", for `Result`",
    ),
    (
        "Shape",
        "({ tag: \"Box\", width: 1 })",
        "an object with the `tag` \"Dot\", \"Circle\", or \"Box\", for `Shape`",
    ),
    (
        "Shape",
        "null",
        "an object with the `tag` \"Dot\", \"Circle\", or \"Box\", for `Shape`",
    ),
    ("fn() -> i32 does ()", "1", "a function"),
    (
        "Node",
        "({ value: 1, next: { value: 2, next: { value: \"3\", next: null } } })",
        "`i32`",
    ),
    ("Node", "({ value: 1, next: { value: 2 } })", "a record"),
    (
        "Node",
        "(() => { const node = { value: 1, next: null }; node.next = node; return node; })()",
        "CONTAINS",
    ),
    ("Array[Node]", "[{ value: 1, next: null }, 2]", "a record"),
];

// [FFI-23]
#[test]
fn a_result_of_javascript_with_the_wrong_shape_is_a_panic() {
    for (position, (ty, value, named)) in WRONG_SHAPES.iter().enumerate() {
        let main = format!(
            "type Shape = | Dot | Circle(f64) | Box {{ width: f64, height: f64 }}\n\ntype Node = {{ \
             value: i32, next: Option[Node] }}\n\nextern \"js\" from \"./page.js\" {{\n  fn value() \
             -> {ty} does ()\n}}\n\nfn main() -> Unit {{ let _ = value() }}\n"
        );
        let page = format!("export const value = () => {value};\n");
        let outcome = run_with_page(&format!("foreign_wrong_shape_{position}"), &main, &page);
        let message = if *named == "CONTAINS" {
            "panic: the foreign function `value` returned a value that contains itself\n".to_owned()
        } else {
            format!("panic: the foreign function `value` returned a value that is not {named}\n")
        };
        assert_eq!(outcome.errors, message, "{ty} from {value}");
        assert_eq!((outcome.output.as_str(), outcome.code), ("", Some(101)));
    }
}

const FUNCTIONS: &str = r#"import std/console with Console

type Handlers = { on_pair: fn((i32, String)) -> Unit }

extern "js" from "./page.js" {
  fn adder() -> fn(i32) -> i32 does () does ()
  fn call(handlers: Handlers) -> Unit does ()
  fn keep[T](value: Option[T]) -> Option[T] does ()
}

fn main() -> Unit does Console {
  let add = adder()
  Console.print_line("${add(1)}")
  Console.print_line("${keep(Some(1)) == Some(1)}")
  call(Handlers { on_pair: fn(_) () })
}

test "a function from JavaScript returns the wrong value" {
  let _ = adder()(2)
}

test "JavaScript calls a function in a record with the wrong value" {
  call(Handlers { on_pair: fn(_) () })
}

test "some of unit cannot cross" {
  let _ = keep(Some(()))
}
"#;

const FUNCTIONS_PAGE: &str = r#"export const adder = () => (number) => (number === 1 ? 2 : "no");
export const call = (handlers) => handlers.on_pair([1]);
export const keep = (value) => value;
"#;

// [FFI-23]
#[test]
fn functions_from_and_to_javascript_check_their_values() {
    let folder = folder::empty("foreign_functions");
    fs::write(folder.join("src/main.ast"), FUNCTIONS).unwrap();
    fs::write(folder.join("src/page.js"), FUNCTIONS_PAGE).unwrap();
    let outcome = run(&folder);
    assert_eq!(outcome.output, "2\ntrue\n");
    let message = "panic: the foreign function `call` called a function with a value that is not \
                   a tuple, an array of 2 values\n";
    assert_eq!(outcome.errors, message);
    let tested = program::asterion(&["test", folder.to_str().unwrap()]);
    let expected = "failed main: a function from JavaScript returns the wrong value: the foreign \
                    function `adder` gave a function that returned a value that is not \
                    `i32`\nfailed main: JavaScript calls a function in a record with the wrong \
                    value: the foreign function `call` called a function with a value that is not \
                    a tuple, an array of 2 values\nfailed main: some of unit cannot cross: the \
                    foreign function `keep` was given `Some` of a value that JavaScript cannot \
                    tell from `None`\n0 of 3 tests passed\n";
    assert_eq!(String::from_utf8(tested.stdout).unwrap(), expected);
}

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
    let outcome = run_with_page("foreign_rows", ROWS, "");
    assert_eq!(outcome.code, Some(1));
    let not_in_row = "error[FFI-27]: foreign code can call this function while the function that \
                      gets it runs, so the row of that function needs every effect of this one";
    assert_eq!(
        outcome.errors.matches(not_in_row).count(),
        3,
        "{}",
        outcome.errors
    );
    let extra = "error[FFI-22]: a foreign function can have only the effect `IO` and the effects \
                 of the functions that it passes to foreign code";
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

const SYSTEM: &str = r#"import std/clock with Clock
import std/console with Console
import std/foreign with IO

extern "js" from "./page.js" {
  fn now(run: kept fn(String) -> Unit does (Console, Clock)) -> Unit does IO, Console, Clock
  fn later(run: kept fn(String) -> Unit does (Console, Clock)) -> Unit does IO, Console, Clock
}

fn show(when: String) -> Unit does Console, Clock {
  Console.print_line("${when}: the clock runs: ${clock.unix_millis(Clock.now()) > 0}")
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
    let outcome = run(&folder);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, output);
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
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
  match try now(refuse) {
    Ok(_) => Console.print_line("no failure")
    Err(text) => Console.print_line("caught: ${text}")
  }
  later(refuse)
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
    let outcome = run(&folder);
    assert_eq!(outcome.output, output);
    assert_eq!(outcome.errors, "error: refused later\n");
    assert_eq!(outcome.code, Some(1));
    let built = program::asterion(&["build", folder.to_str().unwrap()]);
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
    let outcome = run_with_page("foreign_ended", ENDED, ENDED_PAGE);
    assert_eq!(outcome.output, "now: 1\nmain is done\n");
    let message = "panic: `Counter` has no handler: foreign code called a function after `later` \
                   returned, and the handlers of the program around that call answer only while \
                   it runs\n";
    assert_eq!(outcome.errors, message);
    assert_eq!(outcome.code, Some(101));
}

const WAITING: &str = r#"import std/async with Async
import std/clock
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
  Async.sleep(clock.millis(50))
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
        .args(["run", folder.to_str().unwrap()])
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
