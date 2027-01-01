//! What the check of MIR finds in functions with mistakes, written by hand. Each message names the
//! function, the local, and the statement by its number in the printed form.

use asterion_abi::RuntimeFunction;
use asterion_mir::{FunctionId, Program, Statement, Value};
use asterion_mir_counts::Slip;
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

/// The messages of the check.
fn found(program: &Program, stage: Stage) -> String {
    mir::lines(&asterion_mir_verify::verify(program, stage, Cores::ONE))
}

/// `main`: makes text, and gives back its length.
fn length_of_text() -> Program {
    let main = mir::function(
        "main",
        0,
        "s* t* length",
        vec![
            mir::define(0, mir::static_text()),
            mir::define(1, mir::join(0, 0)),
            mir::define(2, Value::Length(mir::l(1))),
            mir::ret(2),
        ],
    );
    asterion_mir_counts::add_counts(mir::program(vec![main]), Cores::ONE)
}

// [ARC-19]
#[test]
fn a_release_that_is_left_out_leaves_a_reference_owned_at_the_end() {
    let mut program = length_of_text();
    assert_eq!(found(&program, Stage::Counted), "");
    assert_eq!(
        asterion_mir_counts::make_slip(&mut program, Slip::LeaveOutRelease),
        program.main
    );
    assert_eq!(
        found(&program, Stage::Counted),
        "in f0 `main`, local l1 `t`, statement 4: the function ends here while it still owns 1 reference (it last changed at statement 1), so an object is left alive"
    );
}

// [ARC-19]
#[test]
fn a_release_too_many_lets_go_of_a_reference_that_is_not_owned() {
    let mut program = length_of_text();
    assert_eq!(
        asterion_mir_counts::make_slip(&mut program, Slip::AddRelease),
        program.main
    );
    assert_eq!(
        found(&program, Stage::Counted),
        "in f0 `main`, local l1 `t`, statement 5: it lets go of a reference that it does not own, so a count is one too low (it last changed at statement 4)"
    );
}

// [ARC-19]
#[test]
fn a_declared_local_without_a_value_cannot_be_let_go_of() {
    let main = mir::function(
        "main",
        1,
        "flag s* matched* t* u*",
        vec![
            mir::define(1, mir::static_text()),
            mir::declare(2),
            mir::when(
                0,
                vec![
                    mir::define(3, mir::join(1, 1)),
                    mir::release(2),
                    mir::release(1),
                    mir::ret(3),
                ],
                vec![],
            ),
            mir::define(4, mir::join(1, 1)),
            mir::set(2, 4),
            mir::release(1),
            mir::ret(2),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Counted),
        "in f0 `main`, local l2 `matched`, statement 4: it lets go of a value that it does not have yet, which would crash the program"
    );
}

// [ARC-19]
#[test]
fn a_local_needs_a_value_on_every_way_to_where_it_is_used() {
    let main = mir::function(
        "main",
        1,
        "flag matched one early",
        vec![
            mir::define(3, Value::Not(mir::l(2))),
            mir::declare(1),
            mir::when(
                0,
                vec![mir::define(2, Value::Number(1)), mir::set(1, 2)],
                vec![],
            ),
            mir::ret(1),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Lowered),
        "\
in f0 `main`, local l2 `one`, statement 0: it is used before it has a value
in f0 `main`, local l1 `matched`, statement 5: it is used where only some ways give it a value (it last changed at statement 4)"
    );
}

// [ARC-19]
#[test]
fn ways_that_meet_must_own_the_same_references() {
    let main = mir::function(
        "main",
        1,
        "flag s* t* zero",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(2, mir::join(1, 1)),
            mir::when(0, vec![mir::release(2)], vec![]),
            mir::define(3, Value::Number(0)),
            mir::release(1),
            mir::ret(3),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Counted),
        "in f0 `main`, local l2 `t`, statement 2: ways meet here on which it owns a different number of references: 0 on the way on which it last changed at statement 3, and 1 on the way on which it last changed at statement 1"
    );
}

// [ARC-19]
#[test]
fn a_loop_must_not_own_more_at_the_start_of_a_round_than_at_the_first() {
    let main = mir::function(
        "main",
        1,
        "n s* t*",
        vec![
            mir::define(1, mir::static_text()),
            mir::repeat(
                1,
                vec![
                    mir::define(2, mir::join(1, 1)),
                    mir::when(0, vec![mir::release(2), mir::leave(1)], vec![]),
                ],
            ),
            mir::release(1),
            mir::ret(0),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Counted),
        "in f0 `main`, local l2 `t`, statement 1: ways meet here on which it owns a different number of references: 0 on the way on which it last changed at the start, and 1 on the way on which it last changed at statement 2"
    );
}

// [ARC-19]
#[test]
fn a_value_is_not_used_after_its_reference_was_let_go_of_or_handed_over() {
    let main = mir::function(
        "main",
        0,
        "s* t* length pair*",
        vec![
            mir::define(0, mir::static_text()),
            mir::define(1, mir::join(0, 0)),
            mir::release(1),
            mir::define(2, Value::Length(mir::l(1))),
            mir::define(
                3,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::release(0),
            mir::ret(3),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Counted),
        "\
in f0 `main`, local l1 `t`, statement 3: it is used after it let go of its reference at statement 2
in f0 `main`, local l0 `s`, statement 5: it lets go of a reference that it does not own, so a count is one too low (it last changed at statement 4)"
    );
}

// [ARC-19]
#[test]
fn a_function_hands_over_only_references_that_it_owns() {
    let keep = mir::function("keep", 1, "x*", vec![mir::ret(0)]);
    assert_eq!(
        found(&mir::program(vec![keep]), Stage::Counted),
        "in f0 `keep`, local l0 `x`, statement 0: it hands over a reference that it does not own, so a count is one too low (it last changed at the start)"
    );
}

// [ARC-19]
#[test]
fn names_refer_to_what_exists_and_labels_to_what_is_around() {
    let main = mir::function(
        "main",
        1,
        "flag value",
        vec![
            mir::define(1, mir::call(7, &[0])),
            mir::define(1, Value::Number(0)),
            mir::labeled(1, vec![mir::again(1)]),
            mir::leave(2),
            mir::dup(1),
            mir::when(0, vec![mir::ret(5)], vec![]),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Counted),
        "\
in f0 `main`, statement 0: there is no function f7
in f0 `main`, local l1 `value`, statement 1: it gets a value a second time, first at statement 0
in f0 `main`, statement 3: '1 is not a loop
in f0 `main`, statement 4: no loop or block '2 is around it
in f0 `main`, statement 7: there is no local l5
in f0 `main`, local l1 `value`, statement 5: a count is changed of a local that holds no objects"
    );
    assert_eq!(
        found(&mir::program(vec![main_again()]), Stage::Lowered),
        "in f0 `main`, local l0 `s`, statement 1: a count is changed before counts are added"
    );
}

/// A function with counts, before they may be added.
fn main_again() -> asterion_mir::Function {
    mir::function(
        "main",
        0,
        "s*",
        vec![
            mir::define(0, Value::Static(asterion_mir::StaticId(0))),
            mir::dup(0),
            mir::ret(0),
        ],
    )
}

// [ARC-19]
#[test]
fn the_check_names_the_function_and_the_local_by_their_numbers() {
    let mut program = length_of_text();
    program
        .functions
        .insert(0, mir::function("empty", 0, "", vec![]));
    program.main = Some(FunctionId(1));
    assert_eq!(
        asterion_mir_counts::make_slip(&mut program, Slip::LeaveOutRelease),
        program.main
    );
    assert_eq!(
        found(&program, Stage::Counted),
        "\
in f0 `empty`: a way through the function ends without return
in f1 `main`, local l1 `t`, statement 4: the function ends here while it still owns 1 reference (it last changed at statement 1), so an object is left alive"
    );
}

/// A counted `main` with an object `old` with one object field, and a borrowed read `borrow`.
fn borrowed_from_old(tail: Vec<Statement>) -> Program {
    let main = mir::function(
        "main",
        0,
        "child* old* borrow* length",
        vec![
            mir::define(
                0,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::dup(0),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::release(0),
            mir::define(2, Value::Field(mir::l(1), 0)),
        ],
    );
    let mut main = main;
    main.body.0.extend(tail);
    mir::program(vec![main])
}

// [ARC-19]
#[test]
fn a_borrowed_local_is_not_used_after_its_base_is_dropped() {
    let program = borrowed_from_old(vec![
        mir::release(1),
        mir::define(3, Value::Length(mir::l(2))),
        mir::ret(3),
    ]);
    // The program is counted by hand; `old` owns the field until statement 5.
    assert_eq!(
        found(&program, Stage::Counted),
        "in f0 `main`, local l2 `borrow`, statement 6: it is used after the base l1 it was read from changed at statement 5, which may have freed it"
    );
}

// [ARC-19], [EXP-07]
#[test]
fn a_borrowed_array_is_not_used_after_its_place_was_emptied() {
    let emptied = vec![mir::l(1), mir::l(3), mir::l(3)];
    let mut program = borrowed_from_old(vec![
        mir::define(3, Value::Number(1)),
        mir::define(4, Value::Runtime(RuntimeFunction::EmptyPlace, emptied)),
        mir::define(5, Value::Length(mir::l(2))),
        mir::release(1),
        mir::ret(5),
    ]);
    let locals = &mut program.functions.first_mut().unwrap().locals;
    let numbers = locals.last().unwrap().clone();
    locals.extend([numbers.clone(), numbers]);
    assert_eq!(
        found(&program, Stage::Counted),
        "in f0 `main`, local l2 `borrow`, statement 7: it is used after the base l1 it was read from changed at statement 6, which may have freed it"
    );
}

// [ARC-19]
#[test]
fn a_borrowed_local_is_not_used_after_its_base_is_set() {
    let main = mir::function(
        "main",
        1,
        "base* borrow* other* length",
        vec![
            mir::define(1, Value::Field(mir::l(0), 0)),
            mir::define(
                2,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::dup(2),
            mir::set(0, 2),
            mir::define(3, Value::Length(mir::l(1))),
            mir::release(2),
            mir::release(0),
            mir::ret(3),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Counted),
        "in f0 `main`, local l1 `borrow`, statement 4: it is used after the base l0 it was read from changed at statement 3, which may have freed it"
    );
}

// [ARC-19]
#[test]
fn a_borrowed_local_is_not_used_after_a_field_of_its_base_is_set() {
    let main = mir::function(
        "main",
        0,
        "child* cell^ borrow* value* length",
        vec![
            mir::define(
                0,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::dup(0),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::release(0),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(
                3,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::dup(3),
            Statement::SetField {
                object: mir::l(1),
                field: 0,
                value: mir::l(3),
            },
            mir::define(4, Value::Length(mir::l(2))),
            mir::release(3),
            mir::release(1),
            mir::ret(4),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Counted),
        "in f0 `main`, local l2 `borrow`, statement 8: it is used after the base l1 it was read from changed at statement 7, which may have freed it"
    );
}

// [ARC-19]
#[test]
fn a_field_of_an_object_that_is_no_cell_never_changes() {
    let main = mir::function(
        "main",
        0,
        "child* old* next* zero",
        vec![
            mir::define(
                0,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::dup(0),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::release(0),
            mir::define(
                2,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::dup(2),
            Statement::SetField {
                object: mir::l(1),
                field: 0,
                value: mir::l(2),
            },
            mir::release(2),
            mir::release(1),
            mir::define(3, Value::Number(0)),
            mir::ret(3),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main]), Stage::Counted),
        "in f0 `main`, local l1 `old`, statement 6: it changes a field of an object that is no cell"
    );
}

// [ARC-19]
#[test]
fn a_borrowed_local_is_not_used_after_its_base_is_handed_over() {
    let main = mir::function(
        "main",
        0,
        "child* old* borrow* next* length",
        vec![
            mir::define(
                0,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(
                3,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(1)],
                },
            ),
            mir::release(3),
            mir::define(4, Value::Length(mir::l(2))),
            mir::ret(4),
        ],
    );
    let text = found(&mir::program(vec![main]), Stage::Counted);
    assert!(
        text.contains("local l2 `borrow`, statement 5: it is used after the base l1 it was read from changed at statement 3"),
        "{text}"
    );
}

// [ARC-19]
#[test]
fn a_borrowed_local_is_not_used_after_an_array_function_changes_its_base() {
    let main = mir::function(
        "main",
        0,
        "child* zero array* borrow* taken* length",
        vec![
            mir::define(
                0,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::define(1, Value::Number(0)),
            mir::define(2, Value::Array(vec![mir::l(0)])),
            mir::define(3, Value::Element(mir::l(2), mir::l(1))),
            mir::define(
                4,
                Value::Runtime(
                    RuntimeFunction::ArrayTakeOwned,
                    vec![mir::l(2), mir::l(1), mir::l(1)],
                ),
            ),
            mir::define(5, Value::Length(mir::l(3))),
            mir::release(4),
            mir::ret(5),
        ],
    );
    let text = found(&mir::program(vec![main]), Stage::Counted);
    assert!(
        text.contains("local l3 `borrow`, statement 5: it is used after the base l2 it was read from changed at statement 4"),
        "{text}"
    );
}

// [ARC-19]
#[test]
fn a_borrowed_local_of_a_cell_is_not_used_after_a_call() {
    let dummy = mir::function(
        "dummy",
        0,
        "result",
        vec![mir::define(0, Value::Number(0)), mir::ret(0)],
    );
    let main = mir::function(
        "main",
        0,
        "child* cell^ borrow* called length other*",
        vec![
            mir::define(
                0,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, mir::call(1, &[])),
            mir::define(4, Value::Length(mir::l(2))),
            mir::define(
                5,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            Statement::SetField {
                object: mir::l(1),
                field: 0,
                value: mir::l(5),
            },
            mir::release(1),
            mir::ret(4),
        ],
    );
    let text = found(&mir::program(vec![main, dummy]), Stage::Counted);
    assert!(
        text.contains("local l2 `borrow`, statement 4: it is used after the base l1 it was read from changed at statement 3"),
        "{text}"
    );
}

// [ARC-19]
#[test]
fn an_object_cannot_be_written_into_a_number_cell() {
    let main = mir::function(
        "main",
        0,
        "zero cell^ read value*",
        vec![
            mir::define(0, Value::Number(0)),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(
                3,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            Statement::SetField {
                object: mir::l(1),
                field: 0,
                value: mir::l(3),
            },
            mir::release(1),
            mir::ret(0),
        ],
    );
    let text = found(&mir::program(vec![main]), Stage::Counted);
    assert!(
        text.contains(
            "local l1 `cell`, statement 4: its class does not match the field of the cell"
        ),
        "{text}"
    );
}

// [ARC-19]
#[test]
fn a_number_cannot_be_written_into_an_object_cell() {
    let main = mir::function(
        "main",
        0,
        "child* cell^ read zero",
        vec![
            mir::define(
                0,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::define(3, Value::Number(0)),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::define(2, Value::Field(mir::l(1), 0)),
            Statement::SetField {
                object: mir::l(1),
                field: 0,
                value: mir::l(3),
            },
            mir::release(1),
            mir::ret(3),
        ],
    );
    let text = found(&mir::program(vec![main]), Stage::Counted);
    assert!(
        text.contains(
            "local l1 `cell`, statement 4: its class does not match the field of the cell"
        ),
        "{text}"
    );
}

// [ARC-19]
#[test]
fn a_borrowed_chain_in_a_loop_is_not_used_after_a_call() {
    let dummy = mir::function(
        "dummy",
        0,
        "result",
        vec![mir::define(0, Value::Number(0)), mir::ret(0)],
    );
    let main = mir::function(
        "main",
        0,
        "child* cell^ one* two* three* four* five* called length other*",
        vec![
            mir::define(
                0,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0)],
                },
            ),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, Value::Copy(mir::l(2))),
            mir::define(4, Value::Copy(mir::l(3))),
            mir::define(5, Value::Copy(mir::l(4))),
            mir::define(6, Value::Copy(mir::l(5))),
            mir::repeat(
                1,
                vec![
                    mir::define(7, mir::call(1, &[])),
                    mir::define(8, Value::Length(mir::l(6))),
                    mir::leave(1),
                ],
            ),
            mir::define(
                9,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            Statement::SetField {
                object: mir::l(1),
                field: 0,
                value: mir::l(9),
            },
            mir::release(1),
            mir::ret(8),
        ],
    );
    let text = found(&mir::program(vec![main, dummy]), Stage::Counted);
    assert!(
        text.contains("local l6 `five`, statement 9: it is used after the base"),
        "{text}"
    );
}
