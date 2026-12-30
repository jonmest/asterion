//! Reuse of an object in place, on small counted functions written by hand. Each test checks that
//! the check of MIR finds nothing in the result.

use asterion_mir::{Statement, Value};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

/// Adds the counts, moves the `Drop`s up, reuses objects in place, checks the result, and gives
/// back function `id` as text.
fn reused(program: asterion_mir::Program, id: usize) -> String {
    let program = asterion_mir_counts::add_counts(program, Cores::ONE);
    let program = asterion_mir_counts::release_early(program, Cores::ONE);
    let program = asterion_mir_counts::reuse_in_place(program, Cores::ONE);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    assert!(mistakes.is_empty(), "{}\n{program}", mir::lines(&mistakes));
    program
        .functions
        .get(id)
        .map(ToString::to_string)
        .unwrap_or_default()
}

// [ARC-14]
#[test]
fn replacing_a_record_with_a_new_one_uses_it_in_place() {
    let main = mir::function(
        "main",
        1,
        "flag old* first new_value next*",
        vec![
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0), mir::l(0)],
                },
            ),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, Value::Number(7)),
            mir::define(
                4,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(2), mir::l(3)],
                },
            ),
            mir::set(1, 4),
            mir::ret(1),
        ],
    );
    let text = reused(mir::program(vec![main]), 0);
    assert!(text.contains("reusable l1 0 {l2, l3}"), "{text}");
    assert!(text.contains("set l1.0 = l2"), "{text}");
}

// [ARC-14]
#[test]
fn a_borrowed_parameter_is_never_changed_in_place() {
    let main = mir::function(
        "main",
        1,
        "thing* value number new_value*",
        vec![
            mir::define(1, Value::Field(mir::l(0), 0)),
            mir::define(2, Value::Number(7)),
            mir::define(
                3,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(1), mir::l(2)],
                },
            ),
            mir::ret(3),
        ],
    );
    let text = reused(mir::program(vec![main]), 0);
    assert!(!text.contains("reusable"), "{text}");
}

/// Runs every count pass and checks the result.
fn simplified_and_reused(program: asterion_mir::Program, id: usize) -> String {
    let program = asterion_mir_counts::add_counts(program, Cores::ONE);
    let program = asterion_mir_counts::release_early(program, Cores::ONE);
    let program = asterion_mir_counts::remove_copies(program, Cores::ONE);
    let program = asterion_mir_counts::remove_borrowed_counts(program, Cores::ONE);
    let program = asterion_mir_counts::reuse_in_place(program, Cores::ONE);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    assert!(mistakes.is_empty(), "{}\n{program}", mir::lines(&mistakes));
    program
        .functions
        .get(id)
        .map(ToString::to_string)
        .unwrap_or_default()
}

// [ARC-14]
#[test]
fn a_borrowed_field_used_after_the_reuse_is_not_changed_in_place() {
    let main = mir::function(
        "main",
        0,
        "s* old* child* count* next* length",
        vec![
            mir::define(0, mir::static_text()),
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0), mir::l(0)],
                },
            ),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, Value::Field(mir::l(1), 1)),
            mir::define(
                4,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0), mir::l(3)],
                },
            ),
            mir::define(5, Value::Length(mir::l(2))),
            mir::set(1, 4),
            mir::ret(5),
        ],
    );
    let text = simplified_and_reused(mir::program(vec![main]), 0);
    assert!(!text.contains("reusable"), "{text}");
}

// [ARC-14]
#[test]
fn an_old_object_not_owned_on_every_way_is_not_reused() {
    let main = mir::function(
        "main",
        1,
        "flag old* child* other* next*",
        vec![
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
                    fields: vec![mir::l(0)],
                },
            ),
            mir::when(0, vec![mir::release(1)], vec![mir::set(1, 3)]),
            mir::define(
                4,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(2)],
                },
            ),
            mir::set(1, 4),
            mir::ret(1),
        ],
    );
    let program = asterion_mir_counts::reuse_in_place(mir::program(vec![main]), Cores::ONE);
    let text = program
        .functions
        .first()
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(!text.contains("reusable"), "{text}");
    assert!(text.contains("l4 = new 0 {l2}"), "{text}");
}

// [ARC-14]
#[test]
fn a_dead_branch_that_never_returns_does_not_make_old_owned() {
    let boom = mir::function(
        "boom",
        0,
        "message*",
        vec![
            mir::define(0, mir::static_text()),
            Statement::Panic(mir::l(0)),
        ],
    );
    let main = mir::function(
        "main",
        1,
        "flag s* old* child* call fresh*",
        vec![
            mir::define(1, mir::static_text()),
            mir::define(
                2,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(1)],
                },
            ),
            mir::define(3, Value::Field(mir::l(2), 0)),
            mir::dup(3),
            mir::when(
                0,
                vec![mir::define(4, mir::call(1, &[]))],
                vec![mir::release(2)],
            ),
            mir::define(
                5,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(3)],
                },
            ),
            mir::set(2, 5),
            mir::ret(2),
        ],
    );
    let program = asterion_mir_counts::reuse_in_place(mir::program(vec![main, boom]), Cores::ONE);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    assert!(mistakes.is_empty(), "{}\n{program}", mir::lines(&mistakes));
    let text = program
        .functions
        .first()
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(!text.contains("reusable"), "{text}");
}

// [ARC-14]
#[test]
fn a_late_dup_does_not_hide_a_borrowed_read_after_reuse() {
    let main = mir::function(
        "main",
        1,
        "flag child* old* borrowed* copy* fresh* length",
        vec![
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![],
                },
            ),
            mir::define(
                2,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(1)],
                },
            ),
            mir::define(3, Value::Field(mir::l(2), 0)),
            mir::define(4, Value::Field(mir::l(2), 0)),
            mir::dup(4),
            mir::when(
                0,
                vec![
                    mir::dup(3),
                    mir::release(2),
                    mir::release(4),
                    Statement::Panic(mir::l(3)),
                ],
                vec![],
            ),
            mir::define(
                5,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(4)],
                },
            ),
            mir::define(6, Value::Length(mir::l(3))),
            mir::release(2),
            mir::set(2, 5),
            mir::ret(2),
        ],
    );
    let program = asterion_mir_counts::reuse_in_place(mir::program(vec![main]), Cores::ONE);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    assert!(mistakes.is_empty(), "{}\n{program}", mir::lines(&mistakes));
    let text = program
        .functions
        .first()
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(!text.contains("reusable"), "{text}");
}

// [ARC-14]
#[test]
fn a_number_is_never_a_fresh_object_to_reuse() {
    let main = mir::function(
        "main",
        0,
        "child* old* read* fresh",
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
            mir::dup(2),
            mir::define(
                3,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(2)],
                },
            ),
            mir::set(1, 3),
            mir::ret(1),
        ],
    );
    let program = asterion_mir_counts::reuse_in_place(mir::program(vec![main]), Cores::ONE);
    let text = program
        .functions
        .first()
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(!text.contains("reusable"), "{text}");
}
