//! Hints about places where a program can panic.

use serde_json::{Value, json};

use crate::memory::{self, Memory};

const ALL: &str = r#"import std/random with Random

fn divide(left: i32, right: i32) -> i32 { left / right }

fn remainder(left: i32, right: i32) -> i32 { left % right }

fn at(items: Array[i32], position: usize) -> i32 { items[position] }

fn option_value(option: Option[i32], message: String) -> i32 { option.expect(message) }

fn result_value(result: Result[i32, String], message: String) -> i32 {
  result.expect(message)
}

fn cut(items: Array[i32], from: usize, to: usize) -> Array[i32] {
  items.slice(from, to)
}

fn split_by(text: String, separator: String) -> Array[String] {
  text.split(separator)
}

fn split_once_by(text: String, separator: String) -> Option[(String, String)] {
  text.split_once(separator)
}

fn replace_part(text: String, part: String) -> String {
  text.replace(part, "x")
}

fn clamp_to(value: i32, low: i32, high: i32) -> i32 {
  value.clamp(low, high)
}

fn between(low: i32, high: i32) -> i32 does Random {
  random.between(low, high)
}

fn random_text(length: usize, characters: String) -> String does Random {
  random.text(length, characters)
}

fn clamp_assoc(value: i32, low: i32, high: i32) -> i32 {
  i32.clamp(value, low, high)
}

fn split_assoc(text: String, separator: String) -> Array[String] {
  String.split(text, separator)
}

fn main() -> Unit {
  let _ = 1
}
"#;

const SAFE: &str = r#"fn divide(left: i32) -> i32 {
  left / 2 + left % 3 + 4 / 2
}

fn float_divide(value: f64) -> f64 {
  value / 2.0 + value % 0.0 + 1.0 / 0.0
}

fn index_in_array() -> i32 {
  [1, 2, 3][1]
}

fn literal_separator(text: String) -> Array[String] {
  text.split(",")
}

fn literal_part(text: String) -> String {
  text.replace("a", "b")
}

fn main() -> Unit {
  let _ = 1
}

test "a test block gets no hints" {
  let divisor = 2
  let items = [1, 2, 3]
  let position = 1
  let value = 6 / divisor + 6 % divisor
  let _ = items[position] + Some(1).expect("value") + value
}
"#;

const ZERO: &str = "fn zero(value: i32) -> i32 { value / 0 }\n\nfn main() -> Unit { let _ = 1 }\n";

const BROKEN: &str = r#"fn divide(left: i32, right: i32) -> i32 { left / right }

fn main() -> Unit { "not a unit" }
"#;

const EXPECTED: [(&str, &str, &str); 14] = [
    (
        "left / right",
        "/",
        "can stop the program when the divisor is 0; `checked_div` gives `None`",
    ),
    (
        "left % right",
        "%",
        "can stop the program when the divisor is 0; `checked_rem` gives `None`",
    ),
    (
        "items[position]",
        "items[position]",
        "stops the program when the position is not in the array; `get` gives `None`",
    ),
    (
        "option.expect(message)",
        "expect",
        "stops the program when the value is `None`; `unwrap_or` gives a value instead",
    ),
    (
        "result.expect(message)",
        "expect",
        "stops the program when the value is `Err`; `or_fail` returns the error instead",
    ),
    (
        "items.slice(from, to)",
        "slice",
        "stops the program when the range is not in the array; `checked_slice` gives `None` instead",
    ),
    (
        "text.split(separator)",
        "split",
        "stops the program when the separator is empty; `checked_split` gives `None` instead",
    ),
    (
        "text.split_once(separator)",
        "split_once",
        "stops the program when the separator is empty; `checked_split_once` gives `None` instead",
    ),
    (
        "text.replace(part, \"x\")",
        "replace",
        "stops the program when the part is empty; `checked_replace` gives `None` instead",
    ),
    (
        "value.clamp(low, high)",
        "clamp",
        "stops the program when low is above high; `checked_clamp` gives `None` instead",
    ),
    (
        "random.between(low, high)",
        "between",
        "stops the program when low is above high; `checked_between` gives `None` instead",
    ),
    (
        "random.text(length, characters)",
        "text",
        "stops the program when there are no characters; `checked_text` gives `None` instead",
    ),
    (
        "i32.clamp(value, low, high)",
        "clamp",
        "stops the program when low is above high; `checked_clamp` gives `None` instead",
    ),
    (
        "String.split(text, separator)",
        "split",
        "stops the program when the separator is empty; `checked_split` gives `None` instead",
    ),
];

fn position(text: &str, offset: usize) -> Value {
    let before = text.get(..offset).unwrap();
    let line = before.matches('\n').count();
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count();
    json!({
        "line": u32::try_from(line).unwrap(),
        "character": u32::try_from(column).unwrap(),
    })
}

fn range_of(source: &str, context: &str, part: &str) -> Value {
    let context_start = source.find(context).unwrap();
    let part_start = context_start + context.find(part).unwrap();
    let end = part_start + part.len();
    json!({
        "start": position(source, part_start),
        "end": position(source, end),
    })
}

fn published_for(source: &str) -> Vec<(String, Vec<Value>)> {
    let mut host = Memory::new(&[("src/main.ast", source)]);
    let messages = [
        memory::initialize(&[]),
        memory::open("src/main.ast", source),
    ];
    let (messages, _) = memory::session(&mut host, &messages);
    memory::published(&messages)
}

// [PKG-24], [MODE-26]
#[test]
fn each_kind_of_operation_that_can_panic_gets_a_hint() {
    let published = published_for(ALL);
    assert_eq!(published.len(), 1, "{published:#?}");
    let diagnostics = &published[0].1;
    assert_eq!(diagnostics.len(), EXPECTED.len(), "{diagnostics:#?}");
    for (diagnostic, (context, part, message)) in diagnostics.iter().zip(EXPECTED) {
        assert_eq!(diagnostic["code"], "can-panic", "{diagnostic:#?}");
        assert_eq!(diagnostic["severity"], 4, "{diagnostic:#?}");
        assert_eq!(diagnostic["source"], "asterion", "{diagnostic:#?}");
        assert_eq!(diagnostic["message"], message, "{diagnostic:#?}");
        assert_eq!(
            diagnostic["range"],
            range_of(ALL, context, part),
            "{diagnostic:#?}"
        );
        assert!(message.chars().count() <= 100, "{message}");
    }
}

// [PKG-24], [TYP-64], [EXP-52]
#[test]
fn literal_divisors_floating_point_a_test_block_and_safe_calls_get_no_hints() {
    assert_eq!(published_for(SAFE), Vec::new());
}

// [PKG-24], [TYP-64]
#[test]
fn a_zero_in_the_code_gets_a_hint_after_its_warning() {
    let published = published_for(ZERO);
    assert_eq!(published.len(), 1, "{published:#?}");
    let diagnostics = &published[0].1;
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert_eq!(diagnostics[0]["code"], "TYP-64");
    assert_eq!(diagnostics[0]["severity"], 2);
    assert_eq!(diagnostics[1]["code"], "can-panic");
    assert_eq!(diagnostics[1]["severity"], 4);
    assert_eq!(
        diagnostics[1]["message"],
        "can stop the program when the divisor is 0; `checked_div` gives `None`"
    );
    assert_eq!(diagnostics[1]["range"], range_of(ZERO, "value / 0", "/"));
}

// [PKG-24]
#[test]
fn a_file_with_an_error_gets_no_hints() {
    let published = published_for(BROKEN);
    assert_eq!(published.len(), 1, "{published:#?}");
    let diagnostics = &published[0].1;
    assert!(!diagnostics.is_empty(), "{diagnostics:#?}");
    for diagnostic in diagnostics {
        assert_eq!(diagnostic["severity"], 1, "{diagnostic:#?}");
        assert!(diagnostic["code"] != "can-panic", "{diagnostic:#?}");
    }
}
