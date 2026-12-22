//! Types of every shape that cross to JavaScript.

use std::fs;
use std::process::Command;

use crate::files::folder;
use crate::files::foreign::page;
use crate::files::run;
use crate::program;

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
    let outcome = run::run_page(&folder);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, SHAPES_OUTPUT);
    let built = program::asterion(&["build", "--target", "browser", folder.to_str().unwrap()]);
    assert!(built.status.success());
    let node = Command::new("node")
        .arg(folder.join("dist/main.js"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(node.stderr).unwrap(), "");
    assert_eq!(String::from_utf8(node.stdout).unwrap(), SHAPES_OUTPUT);
    let tested = program::asterion(&["test", "--target", "browser", folder.to_str().unwrap()]);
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
        let outcome = page::run_with_page(&format!("foreign_wrong_shape_{position}"), &main, &page);
        let message = if *named == "CONTAINS" {
            "panic: the foreign function `value` returned a value that contains itself\n".to_owned()
        } else {
            format!("panic: the foreign function `value` returned a value that is not {named}\n")
        };
        let message = format!("{message}  src/main.ast:9 in main\n");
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
    let outcome = run::run_page(&folder);
    assert_eq!(outcome.output, "2\ntrue\n");
    let message = "panic: the foreign function `call` called a function with a value that is not \
                   a tuple, an array of 2 values\n  src/main.ast:15 in main\n";
    assert_eq!(outcome.errors, message);
    let tested = program::asterion(&["test", "--target", "browser", folder.to_str().unwrap()]);
    let expected = "failed main: a function from JavaScript returns the wrong value: the foreign \
                    function `adder` gave a function that returned a value that is not \
                    `i32`\n  src/main.ast:19 in test \"a function from JavaScript \
                    returns the wrong value\"\nfailed main: JavaScript calls a function in a record \
                    with the wrong value: the foreign function `call` called a function with a value that is not \
                    a tuple, an array of 2 values\n  src/main.ast:22 in test \"JavaScript \
                    calls a function in a record with the wrong value\"\nfailed main: some of unit \
                    cannot cross: the foreign function `keep` was given `Some` of a value that JavaScript cannot \
                    tell from `None`\n  src/main.ast:27 in test \"some of unit \
                    cannot cross\"\n0 of 3 tests passed\n";
    assert_eq!(String::from_utf8(tested.stdout).unwrap(), expected);
}
