//! A value leaves its map before code changes it, and only where nobody can see that (TYP-91).
//!
//! Each program finds the place of a key, reads the value there, and puts another one there, as `update` does.

use asterion_abi::{PlaceStep, RuntimeFunction};
use asterion_mir::{GlobalId, Statement, Value};

use crate::passes;

fn runtime(function: RuntimeFunction, arguments: &[u32]) -> Value {
    Value::Runtime(
        function,
        arguments.iter().map(|local| passes::l(*local)).collect(),
    )
}

/// `map = map.update(key, …)`, where `map` is the local 2, the place 3, the old value 4, and the new one 5. `between`
/// stands after the value was read.
fn step(map: u32, between: Vec<Statement>) -> Vec<Statement> {
    let mut step = vec![
        passes::define(3, runtime(RuntimeFunction::MapFind, &[map, 1, 1, 1])),
        passes::define(4, runtime(RuntimeFunction::MapValue, &[map, 3, 1])),
    ];
    step.extend(between);
    step.push(passes::define(
        5,
        runtime(RuntimeFunction::ArrayPushOwned, &[4, 1, 1]),
    ));
    step
}

const LOCALS: &str =
    "given* key map* place old* new* changed* other* read* path zero emptied called state*";

/// In a variable of its own.
fn in_variable(between: Vec<Statement>) -> String {
    let mut body = vec![
        Statement::Declare(passes::l(2)),
        Statement::Set(passes::l(2), passes::l(0)),
    ];
    body.extend(step(2, between));
    body.push(passes::define(
        6,
        runtime(RuntimeFunction::MapPutOwned, &[2, 3, 1, 5, 1]),
    ));
    body.extend([
        Statement::Set(passes::l(2), passes::l(6)),
        Statement::Return(passes::l(2)),
    ]);
    passes::main_of(&passes::simplified(vec![passes::function(
        "main", 2, LOCALS, body,
    )]))
}

/// In the field 0 of a record in a cell.
fn in_cell(between: Vec<Statement>) -> String {
    let locals = LOCALS.replace("given*", "given^");
    let way = [PlaceStep::Cell, PlaceStep::Field(0)];
    let mut body = vec![
        passes::define(8, Value::Field(passes::l(0), 0)),
        passes::define(2, Value::Field(passes::l(8), 0)),
    ];
    body.extend(step(2, between));
    body.extend([
        passes::define(9, Value::Number(PlaceStep::path(&way).unwrap_or(0))),
        passes::define(10, Value::Number(0)),
        passes::define(11, runtime(RuntimeFunction::EmptyPlace, &[0, 9, 10])),
        passes::define(6, runtime(RuntimeFunction::MapPutOwned, &[2, 3, 1, 5, 1])),
        passes::define(13, passes::object(0, &[6])),
        Statement::SetField {
            object: passes::l(0),
            field: 0,
            value: passes::l(13),
        },
        Statement::Return(passes::l(1)),
    ]);
    passes::main_of(&passes::simplified(vec![passes::function(
        "main", 2, &locals, body,
    )]))
}

/// Where a text begins, one after the other.
fn is_in_order(text: &str, parts: &[&str]) -> bool {
    let found: Vec<Option<usize>> = parts.iter().map(|part| text.find(part)).collect();
    found.iter().all(Option::is_some) && found.is_sorted()
}

// [TYP-91]
#[test]
fn a_value_leaves_the_map_of_a_variable_after_that_was_held() {
    let text = in_variable(vec![]);
    assert!(
        is_in_order(
            &text,
            &[
                "ast_map_find",
                "ast_map_hold",
                "ast_map_take",
                "ast_map_put_owned"
            ]
        ),
        "{text}"
    );
    // What the call needs of the variable has a reference of its own, so it can stand in between.
    let called = passes::define(12, Value::CallClosure(passes::l(0), vec![passes::l(1)]));
    let text = in_variable(vec![called]);
    assert!(
        is_in_order(
            &text,
            &[
                "ast_map_hold",
                "ast_map_take",
                "call closure",
                "ast_map_put_owned"
            ]
        ),
        "{text}"
    );
}

// [TYP-91]
#[test]
fn a_map_leaves_its_cell_before_the_value_leaves_the_map() {
    let text = in_cell(vec![]);
    assert!(
        is_in_order(
            &text,
            &[
                "ast_map_find",
                "ast_empty_place",
                "ast_map_hold",
                "ast_map_take"
            ]
        ),
        "{text}"
    );
}

// [TYP-91], [EFF-04]
#[test]
fn a_map_stays_in_its_cell_while_other_code_can_look() {
    let called = passes::define(12, Value::CallClosure(passes::l(1), vec![passes::l(1)]));
    let in_a_branch = passes::when(1, vec![called.clone()], vec![]);
    // Somebody else gets the record with the map.
    let looked = Statement::SetGlobal(GlobalId(0), passes::l(8));
    let ended = passes::when(1, vec![Statement::Return(passes::l(1))], vec![]);
    for between in [called, in_a_branch, looked, ended] {
        let text = in_cell(vec![between]);
        assert!(!text.contains("ast_map_take"), "{text}");
        assert!(
            is_in_order(&text, &["ast_map_value", "ast_empty_place"]),
            "{text}"
        );
    }
}

/// `let old = map; map = other; old.update(…)`
// [TYP-91]
#[test]
fn a_variable_with_another_map_by_now_is_not_held() {
    let mut body = vec![
        Statement::Declare(passes::l(2)),
        Statement::Set(passes::l(2), passes::l(0)),
        passes::define(7, Value::Copy(passes::l(2))),
        passes::define(8, runtime(RuntimeFunction::MapHold, &[0])),
        Statement::Set(passes::l(2), passes::l(8)),
    ];
    body.extend(step(7, vec![]));
    body.extend([
        passes::define(6, runtime(RuntimeFunction::MapPutOwned, &[7, 3, 1, 5, 1])),
        passes::define(13, passes::object(0, &[6, 2])),
        Statement::Return(passes::l(13)),
    ]);
    let text = passes::main_of(&passes::simplified(vec![passes::function(
        "main", 2, LOCALS, body,
    )]));
    assert!(!text.contains("ast_map_hold(l2)"), "{text}");
}
