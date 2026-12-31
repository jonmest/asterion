//! Closures and handlers that each round of a loop would make in the same way.

use asterion_mir::{Block, FunctionId, GlobalId, LabelId, Statement, Value};

use crate::passes;

/// Where a round of the loop makes the object.
#[derive(Clone, Copy)]
enum Makes {
    Always,
    InABranch,
}

/// A loop that makes `made` in local 4 in each round and keeps it. Parameters 0 and 1 are
/// numbers, local 2 is one that changes in each round, and local 3 a function value. Gives back the text of the function.
fn in_a_loop(made: Value, makes: Makes) -> String {
    let object = vec![
        passes::define(4, made),
        passes::define(5, Value::CallClosure(passes::l(3), vec![passes::l(4)])),
    ];
    let mut round = match makes {
        Makes::Always => object,
        Makes::InABranch => vec![passes::when(1, object, vec![])],
    };
    round.extend([
        passes::define(6, Value::CallClosure(passes::l(3), vec![passes::l(0)])),
        Statement::Set(passes::l(2), passes::l(6)),
        passes::when(2, vec![Statement::Break(LabelId(1))], vec![]),
    ]);
    let body = vec![
        passes::define(2, Value::Copy(passes::l(0))),
        passes::define(3, Value::Global(GlobalId(0))),
        Statement::Loop(LabelId(1), Block(round)),
        Statement::Return(passes::l(1)),
    ];
    let locals = "first second changes step* made* kept next";
    let main = passes::function("main", 2, locals, body);
    // It reads what the closure captured, which would be left out otherwise, and be the same in each round then.
    let code = vec![
        passes::define(3, Value::Field(passes::l(0), 1)),
        Statement::Return(passes::l(3)),
    ];
    let code = passes::function("code", 3, "itself* handlers given captured", code);
    let program = passes::simplified(vec![main, code]);
    program.functions.first().unwrap().to_string()
}

fn closure(captured: u32) -> Value {
    Value::Closure(FunctionId(1), vec![passes::l(captured)])
}

/// Whether `what` stands before the loop.
fn is_before(text: &str, what: &str) -> bool {
    assert_eq!(text.matches(what).count(), 1, "{text}");
    text.find(what).unwrap() < text.find("loop").unwrap()
}

// [ARC-11]
#[test]
fn a_closure_that_is_the_same_in_each_round_is_made_once() {
    assert!(is_before(
        &in_a_loop(closure(1), Makes::Always),
        "= closure"
    ));
}

// [ARC-11]
#[test]
fn a_closure_with_a_value_of_the_round_is_made_in_the_round() {
    assert!(!is_before(
        &in_a_loop(closure(2), Makes::Always),
        "= closure"
    ));
}

/// Many loops never come by the branch.
// [ARC-11]
#[test]
fn a_closure_in_a_branch_stays_there() {
    assert!(!is_before(
        &in_a_loop(closure(1), Makes::InABranch),
        "= closure"
    ));
}

/// Somebody can change a record in its place if nobody else has it, and could not if the loop kept it.
// [ARC-11], [EXP-07]
#[test]
fn a_record_is_made_in_each_round() {
    assert!(!is_before(
        &in_a_loop(passes::object(0, &[1]), Makes::Always),
        "= new"
    ));
}
