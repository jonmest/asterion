//! Programs with and without mistakes in `tests/cases/`.

use std::fmt::Write;

use insta::assert_snapshot;

use crate::project::Project;

fn split(cases: &'static str) -> impl Iterator<Item = &'static str> {
    cases.trim_end_matches('\n').split("\n----\n")
}

/// All programs, each with its problems.
fn report(cases: &'static str) -> String {
    let mut report = String::new();
    for case in split(cases) {
        let problems = Project::new(case).problems();
        assert!(!problems.is_empty(), "should have a problem:\n{case}");
        writeln!(report, "{case}\n=> {}\n", problems.join("\n=> ")).unwrap();
    }
    report
}

/// What derived code needs of `std/debug`.
const DEBUG: &str = "\
pub type DebugParts = | Text(String) | List(Array[DebugParts]) | Object(Array[(String, DebugParts)])
";

/// What derived code needs of `std/encoding`.
const ENCODING: &str = "
pub type Value = | Null
pub type DecodeError = { place: String }
pub trait Shaped { fn shape() -> Shape }
pub trait ValueWriter {
  fn write_value(self, value: Value) -> Unit
  fn write_null(self) -> Unit
  fn write_boolean(self, value: Bool) -> Unit
  fn write_number(self, value: i64) -> Unit
  fn write_text(self, value: String) -> Unit
  fn write_bytes(self, value: Array[u8]) -> Unit
  fn begin_list(self) -> Unit
  fn end_list(self) -> Unit
  fn begin_object(self) -> Unit
  fn end_object(self) -> Unit
  fn write_field(self, first: Bool, name: String) -> Unit
  fn write_comma(self) -> Unit
}
pub trait Encode {
  fn encode(self) -> Value
  fn write[R: ValueWriter](self, writer: R) -> Unit { () }
}
pub trait ValueReader {
  fn take_text(self) -> Option[String]
  fn open_object(self) -> Bool
  fn next_field(self, first: Bool) -> Option[String]
  fn failed(self) -> Bool
}
pub trait Decode {
  fn decode(value: Value) -> Self does Fail[DecodeError]
  fn read[R: ValueReader](reader: R) -> Option[Self] { None }
}
pub trait Codec = Encode + Decode
pub type Shape =
  | Fields(fn() -> Array[(String, Shape)])
  | Variants(fn() -> Array[(String, Array[(String, Shape)])])
  | AnyValue
";

/// The functions that derived code calls.
const DERIVED: &str = "
import std/encoding (Decode, DecodeError, Shape, Value, ValueReader)

pub fn shape_of[T](_type: fn(T) -> Unit) -> Shape { AnyValue }
pub fn read_one[T: Decode, R: ValueReader](reader: R) -> Option[T] { None }
pub fn decode_field[T](value: Value, name: String, position: usize) -> T does Fail[DecodeError] { stop() }
pub fn decode_variant(value: Value) -> String does Fail[DecodeError] { stop() }
pub fn decode_value[T](value: Value, position: usize, count: usize) -> T does Fail[DecodeError] {
  stop()
}
pub fn unknown_variant[T](name: String) -> T does Fail[DecodeError] { stop() }
fn stop[T]() -> T does Fail[DecodeError] { Fail.raise(DecodeError { place: \"\" }) }
";

/// The function that derived code gives a value to that an own function checks.
const READING: &str = "
import std/encoding (DecodeError)

pub fn checked[A, T, X](value: A, check: fn(A) -> T does Fail[X]) -> T does Fail[DecodeError] {
  Fail.raise(DecodeError { place: \"\" })
}
";

/// What an API needs of `std/net/remote` (PRG-20).
const REMOTE: &str = "
pub type CallProblem = | Unreachable
pub type Api = { path: String }
pub fn api(path: String, version: String, reads: Array[String]) -> Api { Api { path } }
";

// [MOD-06], [MOD-08], [MOD-11], [MOD-24], [MOD-33]
#[test]
fn valid_programs() {
    for case in split(include_str!("../cases/valid.txt")) {
        let problems = Project::new(case).problems();
        assert!(problems.is_empty(), "{case}\n{}", problems.join("\n"));
    }
}

// [MOD-04], [MOD-05], [MOD-08], [MOD-10], [MOD-11], [MOD-12], [MOD-22]
#[test]
fn mistakes_with_modules() {
    assert_snapshot!(report(include_str!("../cases/modules_invalid.txt")));
}

// [MOD-05], [MOD-12], [MOD-31], [MOD-32], [MOD-33], [MOD-34]
#[test]
fn mistakes_with_indexes() {
    assert_snapshot!(report(include_str!("../cases/indexes_invalid.txt")));
}

// [FFI-01], [MOD-11], [MOD-12]
#[test]
fn mistakes_with_the_visibility_of_foreign_functions() {
    assert_snapshot!(report(include_str!(
        "../cases/foreign_visibility_invalid.txt"
    )));
}

// [FFI-01], [MOD-11]
#[test]
fn foreign_functions_with_a_visibility() {
    let code = include_str!("../cases/foreign_visibility_valid.txt");
    let problems = Project::new(code).problems();
    assert!(problems.is_empty(), "{code}\n{}", problems.join("\n"));
}

// [MOD-24], [MOD-29], [EFF-08]
#[test]
fn mistakes_with_names() {
    assert_snapshot!(report(include_str!("../cases/names_invalid.txt")));
}

// [GRM-05], [MOD-24], [TYP-13]
#[test]
fn an_alias_of_a_name_that_does_not_exist_says_how_to_write_one_variant() {
    assert_snapshot!(report(include_str!("../cases/alias_invalid.txt")));
}

// [TYP-19], [TYP-38]
#[test]
fn mistakes_in_traits() {
    assert_snapshot!(report(include_str!("../cases/traits_invalid.txt")));
}

#[test]
fn mistakes_in_code() {
    assert_snapshot!(report(include_str!("../cases/code_invalid.txt")));
}

#[test]
fn example_programs() {
    // Its index passes these names on to other packages.
    let api = include_str!("../../../../../design/examples/shop_api/src/shop.ast");
    let api = api.replace("pub(pkg)", "pub");
    let order = include_str!("../../../../../design/examples/shop_backend/src/domain/order.ast");
    let decimal = "pub type Decimal = | Zero\npub fn zero() -> Decimal { Zero }";
    let program = format!(
        "//! file: shop_api\n{api}//! file: domain/order\n{order}//! file: std/core/decimal\n{decimal}\n\
         //! file: std/debug\n{DEBUG}//! file: std/encoding\n{ENCODING}\
         //! file: std/encoding/inner/derived\n{DERIVED}//! file: std/encoding/inner/reading\n{READING}\
         //! file: std/net/remote\n{REMOTE}"
    );
    let problems = Project::new(&program).problems();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// [TYP-16], [EXP-26]
#[test]
fn a_function_with_equals_still_needs_the_type_of_its_result() {
    let cases = [
        (
            "fn double(x: i32) = x",
            "error[TYP-16] `(x: i32)`: a function needs the type of its result: write `-> i32` after the parameters",
        ),
        (
            "fn double(x: i32) = x * 2",
            "error[TYP-16] `(x: i32)`: a function needs the type of its result, as in `-> Unit`",
        ),
    ];
    for (program, expected) in cases {
        assert_eq!(
            Project::new(program).problems(),
            [format!("main:1 {expected}")],
            "{program}"
        );
    }
}

// [TYP-16]
#[test]
fn a_missing_type_says_what_to_write_when_the_value_shows_it() {
    let cases = [
        (
            "fn max[T](a: T, b: T) { if a > b { a } else { b } }",
            "error[TYP-16] `(a: T, b: T)`: a function needs the type of its result: write `-> T` after the parameters",
        ),
        (
            "fn a(x: i32) { x }",
            "error[TYP-16] `(x: i32)`: a function needs the type of its result: write `-> i32` after the parameters",
        ),
        (
            "fn a() { \"text\" }",
            "error[TYP-16] `()`: a function needs the type of its result: write `-> String` after the parameters",
        ),
        (
            "fn a(x: i32) { let y = x; y }",
            "error[TYP-16] `(x: i32)`: a function needs the type of its result, as in `-> Unit`",
        ),
        (
            "let houses = [2, 7, 9]",
            "error[TYP-16] `houses`: a top-level `let` needs a type, as in `let houses: Array[i32] = ...` or `let houses: List[i32] = ...`",
        ),
        (
            "let size = 60 * 60",
            "error[TYP-16] `size`: a top-level `let` needs a type, as in `let size: i32 = ...`",
        ),
        (
            "let big = 5000000000",
            "error[TYP-16] `big`: a top-level `let` needs a type, because `5000000000` is too \
             large for `i32`, which ends at 2147483647: write `let big: i64 = ...`",
        ),
        (
            "let other = make()\nfn make() -> i32 { 1 }",
            "error[TYP-16] `other`: a top-level `let` needs a type, as in `let limit: i32 = 10`",
        ),
    ];
    for (program, expected) in cases {
        assert_eq!(
            Project::new(program).problems(),
            [format!("main:1 {expected}")],
            "{program}"
        );
    }
}

// [TYP-16]
#[test]
fn a_literal_is_the_type_of_a_top_level_let() {
    let program = "
let a = 10
let b = 0.25
let c = \"tea\"
let d = \"a ${c}\"
let e = true
let f = 'x'
let g = -1
let h = -0.5
let i = 7u8
let j = 1.5f32
let k = 0xFF
let l = -2147483648
pub let m = 3
";
    let problems = Project::new(program).problems();
    assert!(problems.is_empty(), "{problems:#?}");
}

// [GRM-17]
#[test]
fn a_minus_before_a_number_with_a_dot() {
    assert_snapshot!(report(include_str!("../cases/negative_numbers.txt")));
}

// [TYP-16]
#[test]
fn a_top_level_let_that_is_not_one_literal_needs_a_type() {
    assert_snapshot!(report(include_str!("../cases/literals_invalid.txt")));
}
