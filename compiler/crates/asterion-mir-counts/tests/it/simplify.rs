//! Removing unnecessary copies and borrowed counts, on small counted functions written by hand.
//! Each test checks that the check of MIR finds nothing in the result.

use asterion_mir::Value;
use asterion_mir_verify::Stage;

use crate::mir;

fn simplified(program: asterion_mir::Program, id: usize) -> String {
    let program = asterion_mir_counts::add_counts(program);
    let program = asterion_mir_counts::release_early(program);
    let program = asterion_mir_counts::remove_copies(program);
    let program = asterion_mir_counts::remove_borrowed_counts(program);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted);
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
