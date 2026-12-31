//! When a value that a loop reads gets its count, if some round keeps it.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Statement, Value};

use crate::mir;

/// A loop over an array that the function made. It reads an item into local 5 in each round, and does what `keep` says with
/// it if parameter 1 is not zero. The array is needed in the next round, and not after the loop.
fn over_items(keep: Vec<Statement>) -> String {
    let round = vec![
        mir::define(4, Value::Length(mir::l(2))),
        mir::when(4, vec![], vec![mir::leave(1)]),
        mir::define(5, Value::Element(mir::l(2), mir::l(3))),
        mir::define(6, Value::Length(mir::l(5))),
        mir::when(1, keep, vec![]),
    ];
    let body = vec![
        mir::define(2, Value::Array(vec![mir::l(0), mir::l(0)])),
        mir::define(3, Value::Number(0)),
        mir::repeat(1, round),
        mir::define(8, Value::Array(vec![])),
        mir::ret(8),
    ];
    let locals = "item* wanted items* at left one* length kept* nothing*";
    let function = mir::function("main", 2, locals, body);
    mir::counted(mir::program(vec![function]), 0)
}

/// Changes the item in its place, if nobody else has it.
fn change() -> Statement {
    let arguments = vec![mir::l(5), mir::l(3), mir::l(3)];
    mir::define(
        7,
        Value::Runtime(RuntimeFunction::ArrayPushOwned, arguments),
    )
}

/// Whether the item gets its count only in the branch that keeps it.
fn is_late(text: &str) -> bool {
    assert_eq!(text.matches("dup l5").count(), 1, "{text}");
    text.find("if l1") < text.find("dup l5")
}

// [ARC-14]
#[test]
fn an_item_that_some_round_keeps_gets_its_count_there() {
    let text = over_items(vec![mir::define(7, Value::Array(vec![mir::l(5)]))]);
    assert!(is_late(&text), "{text}");
    // The array has the item as well, so this changes a copy in any case.
    let text = over_items(vec![change()]);
    assert!(is_late(&text), "{text}");
}

/// The array goes before the change, and then nobody else has the item. So nothing is copied.
// [ARC-14], [EXP-07]
#[test]
fn an_item_that_changes_after_the_last_round_has_its_own_count_before() {
    let text = over_items(vec![change(), mir::ret(7)]);
    assert!(!is_late(&text), "{text}");
    let [gone, changed] = ["drop l2", "ast_array_push_owned"].map(|what| text.find(what));
    assert!(gone.is_some() && gone < changed, "{text}");
}

/// Nothing runs after a `return`, so the array goes before it, and after the item got its count.
// [ARC-14]
#[test]
fn an_item_that_a_loop_gives_back_outlives_the_array() {
    let text = over_items(vec![mir::ret(5)]);
    let (_, kept) = text.split_once("if l1").unwrap_or_default();
    let at = ["dup l5", "drop l2", "return l5"].map(|what| kept.find(what));
    assert!(at.iter().all(Option::is_some) && at.is_sorted(), "{text}");
}

/// Outside of a loop, the array can go right after the item was read.
// [ARC-14], [EXP-07]
#[test]
fn an_item_that_is_read_once_has_its_own_count() {
    let body = vec![
        mir::define(2, Value::Array(vec![mir::l(0)])),
        mir::define(3, Value::Number(0)),
        mir::define(5, Value::Element(mir::l(2), mir::l(3))),
        change(),
        mir::ret(7),
    ];
    let locals = "item* wanted items* at left one* length kept*";
    let function = mir::function("main", 2, locals, body);
    let text = mir::counted(mir::program(vec![function]), 0);
    let [gone, changed] = ["drop l2", "ast_array_push_owned"].map(|what| text.find(what));
    assert!(gone.is_some() && gone < changed, "{text}");
}
