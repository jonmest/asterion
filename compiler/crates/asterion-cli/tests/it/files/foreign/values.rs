//! Values that cross to JavaScript and back, and are checked.

use crate::files::foreign::page;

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
    let outcome = page::run_with_page("foreign_results", RESULTS, PAGE);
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
    let outcome = page::run_with_page("foreign_pure", main, page);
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

/// Runs every third program of `WRONG`, starting with the one at `first`: all of them in one test
/// take longer than a test may when the machine is busy.
fn check_wrong_results(first: usize) {
    for (position, (ty, value, named)) in WRONG.iter().enumerate().skip(first).step_by(3) {
        let main = format!(
            "type Point = {{ x: i32, name: String }}\n\ntype Boxed[T] = {{ value: T }}\n\nextern \"js\" from \"./page.js\" {{\n  fn \
             value() -> {ty} does ()\n}}\n\nfn main() -> Unit {{ let _ = value() }}\n"
        );
        let page = format!("export const value = () => {value};\n");
        let outcome = page::run_with_page(&format!("foreign_wrong_{position}"), &main, &page);
        let message = format!(
            "panic: the foreign function `value` returned a value that is not {named}\n  \
             src/main.ast:9 in main\n"
        );
        assert_eq!(outcome.errors, message, "{ty} from {value}");
        assert_eq!((outcome.output.as_str(), outcome.code), ("", Some(101)));
    }
}

// [FFI-23]
#[test]
fn a_wrong_result_of_javascript_is_a_panic() {
    check_wrong_results(0);
}

// [FFI-23]
#[test]
fn a_wrong_result_of_javascript_is_a_panic_second_third() {
    check_wrong_results(1);
}

// [FFI-23]
#[test]
fn a_wrong_result_of_javascript_is_a_panic_last_third() {
    check_wrong_results(2);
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
    let outcome = page::run_with_page("foreign_called", CALLED, CALLING);
    assert_eq!(outcome.output, "111\n");
    let message = "panic: the foreign function `wrong` called a function with a value that is not \
                   `i32`\n  src/main.ast:12 in main\n";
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
    let outcome = page::run_with_page("foreign_kept", KEPT, CHANGING);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "3 true true\n7 t true\n");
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
    let outcome = page::run_with_page("opaque_is_the_type_inside", main, page);
    assert_eq!(
        outcome.output,
        "string a@b.c string a@b.c number 1 number 1\n"
    );
}
