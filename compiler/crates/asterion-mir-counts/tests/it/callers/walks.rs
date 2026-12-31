//! Variables that walk through what the caller keeps, on small functions written by hand.

use asterion_mir::{Statement, Value};

use crate::mir;

/// `walk(list, wanted)`: a variable goes along the list, whose second field is the next part. At the end, `last` says
/// what comes, with the variable in local 2. Local 5 and those after it are for `last` and `round`.
fn walk(round: Vec<Statement>, last: Vec<Statement>) -> String {
    let mut code = vec![mir::define(3, Value::Tag(mir::l(2)))];
    code.extend(round);
    code.extend([
        mir::when(3, vec![], last),
        mir::define(4, Value::Field(mir::l(2), 1)),
        mir::set(2, 4),
    ]);
    let body = vec![mir::define(2, Value::Copy(mir::l(0))), mir::repeat(1, code)];
    let locals = "list* wanted rest* tag next* text* more*";
    let function = mir::function("walk", 2, locals, body);
    mir::counted(mir::program(vec![function]), 0)
}

fn has_counts(text: &str) -> bool {
    text.contains("dup") || text.contains("drop")
}

// [ARC-14]
#[test]
fn a_variable_that_walks_along_a_list_of_the_caller_needs_no_counts() {
    let text = walk(vec![], vec![mir::ret(3)]);
    assert!(!has_counts(&text), "{text}");
}

/// The item belongs to the part of the list that the variable had before it went on.
// [ARC-14], [ARC-19]
#[test]
fn what_was_read_from_a_variable_that_walks_is_there_after_it_went_on() {
    let body = vec![
        mir::define(2, Value::Copy(mir::l(0))),
        mir::define(3, Value::Field(mir::l(2), 0)),
        mir::define(4, Value::Field(mir::l(2), 1)),
        mir::set(2, 4),
        mir::define(5, Value::Length(mir::l(3))),
        mir::when(1, vec![mir::ret(5)], vec![]),
        mir::define(6, Value::Tag(mir::l(2))),
        mir::ret(6),
    ];
    let locals = "list* wanted rest* item* next* length tag";
    let function = mir::function("reads", 2, locals, body);
    let text = mir::counted(mir::program(vec![function]), 0);
    assert!(!has_counts(&text), "{text}");
}

/// Whoever gets the value needs a reference, and so do the parts before it.
// [ARC-14]
#[test]
fn a_variable_that_is_given_back_or_kept_has_a_reference_of_its_own() {
    let text = walk(vec![], vec![mir::ret(2)]);
    assert!(has_counts(&text), "{text}");
    let keeps = vec![mir::define(6, Value::Array(vec![mir::l(2)]))];
    let text = walk(keeps, vec![mir::ret(3)]);
    assert!(has_counts(&text), "{text}");
}

/// The caller does not have the new text, so somebody has to let go of it.
// [ARC-14]
#[test]
fn a_variable_that_can_have_a_new_value_has_a_reference_of_its_own() {
    let new = vec![
        mir::define(5, mir::join(0, 0)),
        mir::when(1, vec![mir::set(2, 5)], vec![]),
    ];
    let text = walk(new, vec![mir::ret(3)]);
    assert!(has_counts(&text), "{text}");
}

/// Any call can put something else into a cell, and then nobody has what was in it.
// [ARC-14]
#[test]
fn a_variable_that_gets_what_was_in_a_cell_has_a_reference_of_its_own() {
    let body = vec![
        mir::declare(2),
        mir::define(3, Value::Field(mir::l(0), 0)),
        mir::set(2, 3),
        mir::define(4, Value::CallClosure(mir::l(1), vec![])),
        mir::define(5, Value::Length(mir::l(2))),
        mir::ret(5),
    ];
    let locals = "cell^ change* kept* read* done length";
    let function = mir::function("reads", 2, locals, body);
    let text = mir::counted(mir::program(vec![function]), 0);
    assert!(text.contains("dup"), "{text}");
}
