//! Which parameters a function takes over from its callers, on small functions written by hand.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Function, Value};

use crate::mir;

/// `push(items, item)`: a function that changes the array it gets.
fn push() -> Function {
    let changed = Value::Runtime(
        RuntimeFunction::ArrayPushOwned,
        vec![mir::l(0), mir::l(1), mir::l(2)],
    );
    mir::function(
        "push",
        2,
        "items* item kind changed*",
        vec![
            mir::define(2, Value::Number(0)),
            mir::define(3, changed),
            mir::ret(3),
        ],
    )
}

/// `through(items, item)`: calls function 1 with both.
fn through() -> Function {
    mir::function(
        "through",
        2,
        "items* item changed*",
        vec![mir::define(2, mir::call(1, &[0, 1])), mir::ret(2)],
    )
}

// [ARC-14], [EXP-07]
#[test]
fn a_function_takes_over_what_it_changes_also_through_another_one() {
    let program = mir::program(vec![through(), push()]);
    let through = mir::counted(program.clone(), 0);
    assert!(through.starts_with("through(take l0, l1)"), "{through}");
    assert!(through.contains("call f1(take l0, l1)"), "{through}");
    let push = mir::counted(program, 1);
    assert!(push.starts_with("push(take l0, l1)"), "{push}");
    assert!(!push.contains("dup") && !push.contains("drop"), "{push}");
}

// [ARC-14], [EXP-07]
#[test]
fn a_caller_that_still_needs_the_value_keeps_a_reference() {
    let main = mir::function(
        "main",
        0,
        "items* one changed* length",
        vec![
            mir::define(0, Value::Array(vec![])),
            mir::define(1, Value::Number(1)),
            mir::define(2, mir::call(1, &[0, 1])),
            mir::define(3, Value::Length(mir::l(0))),
            mir::ret(3),
        ],
    );
    let text = mir::counted(mir::program(vec![main, push()]), 0);
    let [dup, call, read] =
        ["dup l0", "call f1(take l0, l1)", "length l0"].map(|what| text.find(what));
    assert!(dup.is_some() && dup < call && call < read, "{text}");
}

// [ARC-14]
#[test]
fn a_function_that_is_also_a_value_borrows_its_parameters() {
    let main = mir::function(
        "main",
        0,
        "items* one changed* value*",
        vec![
            mir::define(0, Value::Array(vec![])),
            mir::define(1, Value::Number(1)),
            mir::define(2, mir::call(1, &[0, 1])),
            mir::define(3, Value::Closure(asterion_mir::FunctionId(1), vec![])),
            mir::ret(2),
        ],
    );
    let push = mir::counted(mir::program(vec![main, push()]), 1);
    assert!(push.starts_with("push(l0, l1)"), "{push}");
    assert!(push.contains("dup l0"), "{push}");
}

// [ARC-14]
#[test]
fn a_function_that_only_looks_at_a_value_borrows_it() {
    let look = mir::function(
        "look",
        1,
        "items* length",
        vec![mir::define(1, Value::Length(mir::l(0))), mir::ret(1)],
    );
    let text = mir::counted(mir::program(vec![look]), 0);
    assert!(text.starts_with("look(l0)"), "{text}");
    assert!(!text.contains("dup") && !text.contains("drop"), "{text}");
}

// [ARC-14], [EXP-07]
#[test]
fn a_function_takes_over_a_record_that_it_builds_again_and_not_one_that_it_reads_a_part_of() {
    let again = mir::function(
        "again",
        1,
        "found* items* one made*",
        vec![
            mir::define(1, Value::Field(mir::l(0), 0)),
            mir::define(2, Value::Number(1)),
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
    let part = mir::function(
        "part",
        1,
        "found* items*",
        vec![mir::define(1, Value::Field(mir::l(0), 0)), mir::ret(1)],
    );
    let program = mir::program(vec![again, part]);
    let again = mir::counted(program.clone(), 0);
    assert!(again.starts_with("again(take l0)"), "{again}");
    let [let_go, made] = ["drop l0", "new 0"].map(|what| again.find(what));
    assert!(let_go.is_some() && let_go < made, "{again}");
    let part = mir::counted(program, 1);
    assert!(part.starts_with("part(l0)"), "{part}");
}
