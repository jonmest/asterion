//! What code becomes in Core.

use insta::assert_snapshot;

use crate::program;

/// The program in Core, without the prelude, which comes first.
fn core(text: &str) -> String {
    let compilation = program::compile(text);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let core = compilation.program.unwrap().to_string();
    let prelude = program::compile("").program.unwrap().to_string();
    core.strip_prefix(&prelude).unwrap().to_owned()
}

#[test]
fn the_prelude_is_compiled() {
    let program = program::compile("").program.unwrap();
    assert_snapshot!(program.to_string());
}

#[test]
fn blocks_and_conditions() {
    assert_snapshot!(core(
        "
fn larger(a: i32, b: i32) -> i32 {
  let a = a
  let _ = b
  if a > b { a } else { b }
}
fn nothing(x: Bool) -> Unit {
  if x { () }
  {}
}
fn nested() -> u8 { { { 1 } } }
"
    ));
}

#[test]
fn operators() {
    assert_snapshot!(core(
        "
fn numbers(x: i64) -> i64 { -x + 2 * 3 - -4 / x % 5 }
fn smallest() -> i8 { -128 }
fn logic(a: Bool, b: Bool) -> Bool { !a && b || a != b }
fn never() -> i32 { panic(\"a\") + panic(\"b\") }
"
    ));
}

#[test]
fn labeled_arguments_are_evaluated_in_the_order_of_the_code() {
    assert_snapshot!(core(
        "
fn subtract(from: i32, amount: i32) -> i32 { from - amount }
fn f() -> i32 { subtract(1, amount: 2) + subtract(amount: 1 + 1, from: 4) }
"
    ));
}

#[test]
fn tests_know_their_module() {
    assert_snapshot!(core(
        "//! file: shop/price
pub fn total(price: i32) -> i32 { price * 2 }
test \"a \\\"total\\\"\" { assert(total(2) == 4) }
//! file: main
import shop/price
test \"other modules\" { assert(price.total(1) == 2) }
"
    ));
}
