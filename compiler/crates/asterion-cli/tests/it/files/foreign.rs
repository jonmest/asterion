//! Values that come from JavaScript.

use std::fs;

use crate::files::folder;
use crate::files::run::{Outcome, run};

/// Runs a program with the module `main` and the JavaScript file `page.js` next to it.
fn run_with_page(name: &str, main: &str, page: &str) -> Outcome {
    let folder = folder::empty(name);
    fs::write(folder.join("src/main.ast"), main).unwrap();
    fs::write(folder.join("src/page.js"), page).unwrap();
    run(&folder)
}

const RESULTS: &str = r#"import std/console.{Console}
import std/foreign.{IO}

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
  Console.print("${number()} ${zero()} ${big()} ${text()} ${flag()} ${half()} ${letter()}")
  let found = point()
  let rows = numbers()
  Console.print("${rows.len()} ${rows[1][0]} ${found.x} ${found.inside.all[0]} ${same("kept")}")
  Console.print("${not_a_number() == not_a_number()}")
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

/// A type, a value of JavaScript that does not have it, and the type that the message names.
const WRONG: [(&str, &str, &str); 24] = [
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
    ("Array[i32]", "[1, , 3]", "`i32`"),
    ("Point", "null", "a record"),
    ("Point", "[1]", "a record"),
    ("Point", "({})", "`i32`"),
    ("Point", "({ x: 1, name: 2 })", "`String`"),
];

// [FFI-23]
#[test]
fn a_wrong_result_of_javascript_is_a_panic() {
    for (position, (ty, value, named)) in WRONG.iter().enumerate() {
        let main = format!(
            "type Point = {{ x: i32, name: String }}\n\nextern \"js\" from \"./page.js\" {{\n  fn \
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

const CALLED: &str = r#"import std/console.{Console}

type Event = { key: String, count: i32 }

extern "js" from "./page.js" {
  fn each[T](first: T, change: fn(T, Event) -> T, show: fn(T) -> String) -> String does ()
  fn wrong(change: fn(i32) -> i32) -> i32 does ()
}

fn main() -> Unit does Console {
  Console.print(each(1, |sum, event| sum + event.count, |sum| "${sum}"))
  Console.print("${wrong(|number| number)}")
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
