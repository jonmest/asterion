//! What the check of MIR still knows after a block: it forgets what was done to the locals that only
//! the block names, but no mistake with them.

use asterion_mir::{Statement, Value};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

/// The messages of the check for `main` with these locals and this body, whose counts are in it already.
fn found(locals: &str, body: Vec<Statement>) -> String {
    let program = mir::program(vec![mir::function("main", 1, locals, body)]);
    mir::lines(&asterion_mir_verify::verify(
        &program,
        Stage::Counted,
        Cores::ONE,
    ))
}

// [ARC-19]
#[test]
fn a_reference_that_is_left_in_a_block_is_found_on_every_way_out_of_it() {
    let kept = |inside: Vec<Statement>| {
        let mut block = vec![mir::define(1, mir::join(0, 0))];
        block.extend(inside);
        found(
            "text* made* length",
            vec![
                mir::labeled(1, block),
                mir::define(2, Value::Length(mir::l(0))),
                mir::ret(2),
            ],
        )
    };
    for inside in [
        vec![],
        vec![mir::leave(1)],
        vec![mir::labeled(2, vec![mir::leave(1)])],
    ] {
        let text = kept(inside);
        assert!(
            text.contains("local l1 `made`") && text.contains("still owns 1 reference"),
            "{text}"
        );
    }
    assert_eq!(kept(vec![mir::release(1), mir::leave(1)]), "");
}

// [ARC-19]
#[test]
fn a_reference_that_only_some_rounds_let_go_of_is_found() {
    let text = found(
        "flag made*",
        vec![mir::repeat(
            1,
            vec![
                mir::define(1, mir::static_text()),
                mir::when(0, vec![mir::release(1)], vec![]),
            ],
        )],
    );
    assert!(
        text.contains("local l1 `made`") && text.contains("a different number of references"),
        "{text}"
    );
}

// [ARC-19]
#[test]
fn a_value_that_was_read_through_a_local_of_a_block_depends_on_its_object_after_the_block() {
    let new = |field: u32| Value::New {
        tag: 0,
        fields: vec![mir::l(field)],
    };
    let read = |drops_early: bool| {
        let mut body = vec![
            mir::dup(0),
            mir::define(1, new(0)),
            mir::define(2, new(1)),
            mir::labeled(
                1,
                vec![
                    mir::define(3, Value::Field(mir::l(2), 0)),
                    mir::define(4, Value::Field(mir::l(3), 0)),
                    mir::leave(1),
                ],
            ),
        ];
        let length = mir::define(5, Value::Length(mir::l(4)));
        if drops_early {
            body.extend([mir::release(2), length]);
        } else {
            body.extend([length, mir::release(2)]);
        }
        body.push(mir::ret(5));
        found("text* inner* outer* between* read* length", body)
    };
    assert_eq!(read(false), "");
    let text = read(true);
    assert!(
        text.contains("local l4 `read`") && text.contains("which may have freed it"),
        "{text}"
    );
}
