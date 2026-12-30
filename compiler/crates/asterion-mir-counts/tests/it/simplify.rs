//! Removing unnecessary copies and borrowed counts, on small counted functions written by hand.
//! Each test checks that the check of MIR finds nothing in the result.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Block, Statement, Value};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

fn simplified(program: asterion_mir::Program, id: usize) -> String {
    let program = asterion_mir_counts::add_counts(program, Cores::ONE);
    let program = asterion_mir_counts::release_early(program, Cores::ONE);
    let program = asterion_mir_counts::remove_copies(program, Cores::ONE);
    let program = asterion_mir_counts::remove_borrowed_counts(program, Cores::ONE);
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
fn a_copy_read_before_the_variable_changes_needs_no_count() {
    let main = mir::function(
        "main",
        1,
        "flag old* alias* value next* made*",
        vec![
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0), mir::l(0)],
                },
            ),
            mir::define(2, Value::Copy(mir::l(1))),
            mir::define(3, Value::Field(mir::l(2), 0)),
            mir::define(
                4,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(3), mir::l(3)],
                },
            ),
            mir::set(1, 4),
            mir::ret(1),
        ],
    );
    let text = simplified(mir::program(vec![main]), 0);
    assert!(!text.contains("copy l1"), "{text}");
    assert!(!text.contains("dup l2"), "{text}");
}

// [ARC-14]
#[test]
fn a_field_that_is_only_read_before_the_object_changes_stays_borrowed() {
    let main = mir::function(
        "main",
        1,
        "flag child* base* alias* tag*",
        vec![
            mir::define(
                1,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(0), mir::l(0)],
                },
            ),
            mir::define(
                2,
                Value::New {
                    tag: 0,
                    fields: vec![mir::l(1), mir::l(0)],
                },
            ),
            mir::define(3, Value::Field(mir::l(2), 0)),
            mir::define(4, Value::Tag(mir::l(3))),
            mir::set(2, 1),
            mir::ret(4),
        ],
    );
    let text = simplified(mir::program(vec![main]), 0);
    assert!(text.contains("l3 = field l2.0"), "{text}");
    assert!(!text.contains("dup l3"), "{text}");
}

// [ARC-14]
#[test]
fn a_borrowed_read_from_a_closure_cell_keeps_its_count() {
    let main = mir::function(
        "main",
        1,
        "closure* box* value* text_len* length",
        vec![
            mir::define(1, Value::Field(mir::l(0), 0)),
            mir::define(
                2,
                Value::Runtime(RuntimeFunction::TextJoin, vec![mir::l(1), mir::l(1)]),
            ),
            mir::define(3, Value::Field(mir::l(1), 0)),
            mir::define(4, Value::Length(mir::l(3))),
            mir::ret(4),
        ],
    );
    let text = simplified(mir::program(vec![main]), 0);
    assert!(text.contains("dup l3"), "{text}");
}

// [ARC-14]
#[test]
fn a_copy_of_an_array_changed_in_place_keeps_its_count() {
    let main = mir::function(
        "main",
        0,
        "index items* alias* changed* element value next",
        vec![
            mir::define(0, Value::Number(0)),
            mir::define(1, Value::Array(vec![mir::l(0)])),
            mir::define(2, Value::Copy(mir::l(1))),
            mir::define(5, Value::Number(9)),
            mir::define(
                3,
                Value::Runtime(
                    RuntimeFunction::ArrayWithOwned,
                    vec![mir::l(1), mir::l(0), mir::l(5)],
                ),
            ),
            mir::define(4, Value::Element(mir::l(2), mir::l(0))),
            mir::set(1, 3),
            mir::define(6, Value::Number(0)),
            mir::ret(6),
        ],
    );
    let text = simplified(mir::program(vec![main]), 0);
    assert!(text.contains("copy l1"), "{text}");
}

// [ARC-14]
#[test]
fn a_change_in_a_stopped_block_that_falls_through_keeps_the_count() {
    let make = mir::function(
        "make",
        0,
        "made",
        vec![mir::define(0, Value::Number(0)), mir::ret(0)],
    );
    let main = mir::function(
        "main",
        0,
        "old* middle* child* other* called length stopped signal zero",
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
                    fields: vec![mir::l(0)],
                },
            ),
            mir::define(4, mir::call(1, &[])),
            Statement::Stopped {
                value: mir::l(6),
                signal: mir::l(7),
                then: Block(vec![mir::set(1, 3)]),
            },
            mir::define(5, Value::Length(mir::l(2))),
            mir::define(8, Value::Number(0)),
            mir::ret(8),
        ],
    );
    let text = simplified(mir::program(vec![main, make]), 0);
    assert!(text.contains("dup l2"), "{text}");
}

// [ARC-14]
#[test]
fn an_argument_of_a_call_keeps_its_count() {
    let dummy = mir::function(
        "dummy",
        0,
        "result",
        vec![mir::define(0, Value::Number(0)), mir::ret(0)],
    );
    let main = mir::function(
        "main",
        0,
        "child* old* read* made length",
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
            mir::define(3, mir::call(1, &[2])),
            mir::define(4, Value::Length(mir::l(2))),
            mir::ret(4),
        ],
    );
    let text = simplified(mir::program(vec![main, dummy]), 0);
    assert!(text.contains("dup l2"), "{text}");
}

// [ARC-14]
#[test]
fn an_argument_of_a_closure_call_keeps_its_count() {
    let body = mir::function(
        "body",
        0,
        "result",
        vec![mir::define(0, Value::Number(0)), mir::ret(0)],
    );
    let main = mir::function(
        "main",
        0,
        "child* old* read* function* made length",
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
            mir::define(3, Value::Closure(asterion_mir::FunctionId(1), vec![])),
            mir::define(4, Value::CallClosure(mir::l(3), vec![mir::l(2)])),
            mir::define(5, Value::Length(mir::l(2))),
            mir::ret(5),
        ],
    );
    let text = simplified(mir::program(vec![main, body]), 0);
    assert!(text.contains("dup l2"), "{text}");
}

// [ARC-14]
#[test]
fn an_alias_made_through_set_keeps_the_count() {
    let main = mir::function(
        "main",
        0,
        "old* alias* read* zero taken length",
        vec![
            mir::define(0, Value::Array(vec![])),
            mir::define(1, Value::Array(vec![])),
            mir::define(2, Value::Field(mir::l(0), 0)),
            mir::define(3, Value::Number(0)),
            mir::set(1, 0),
            mir::define(
                4,
                Value::Runtime(RuntimeFunction::ArrayTakeOwned, vec![mir::l(1), mir::l(3)]),
            ),
            mir::define(5, Value::Length(mir::l(2))),
            mir::ret(5),
        ],
    );
    let text = simplified(mir::program(vec![main]), 0);
    assert!(text.contains("dup l2"), "{text}");
}

// [ARC-14]
#[test]
fn aliased_parameters_change_each_other() {
    let main = mir::function(
        "main",
        2,
        "one* two* read* zero taken length",
        vec![
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, Value::Number(0)),
            mir::define(
                4,
                Value::Runtime(RuntimeFunction::ArrayTakeOwned, vec![mir::l(0), mir::l(3)]),
            ),
            mir::define(5, Value::Length(mir::l(2))),
            mir::ret(5),
        ],
    );
    let text = simplified(mir::program(vec![main]), 0);
    assert!(text.contains("dup l2"), "{text}");
}

// [ARC-14]
#[test]
fn a_field_read_from_an_object_parameter_keeps_its_count() {
    let main = mir::function(
        "main",
        1,
        "thing* box* read* length",
        vec![
            mir::define(1, Value::Field(mir::l(0), 0)),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, Value::Length(mir::l(2))),
            mir::ret(3),
        ],
    );
    let text = simplified(mir::program(vec![main]), 0);
    assert!(text.contains("dup l2"), "{text}");
}

// [ARC-14]
#[test]
fn a_field_that_is_read_after_its_object_went_into_another_one_keeps_its_count() {
    let object = |fields: &[u32]| Value::New {
        tag: 0,
        fields: fields.iter().map(|field| mir::l(*field)).collect(),
    };
    for taken in [Value::Array(vec![mir::l(1)]), object(&[1])] {
        let main = mir::function(
            "main",
            0,
            "items* inner* read* outer* length both* first*",
            vec![
                mir::define(0, object(&[])),
                mir::define(1, object(&[0])),
                mir::define(2, Value::Field(mir::l(1), 0)),
                mir::define(3, taken),
                mir::define(4, Value::Length(mir::l(2))),
                mir::define(5, object(&[3, 1])),
                mir::define(6, Value::Field(mir::l(5), 0)),
                mir::ret(4),
            ],
        );
        let text = simplified(mir::program(vec![main]), 0);
        assert!(text.contains("dup l2"), "{text}");
    }
}
