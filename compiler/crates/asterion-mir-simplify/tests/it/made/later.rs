//! Where an object is made that only one branch uses.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Block, Function, GlobalId, LabelId, Statement, Value};

use crate::passes;

/// Makes an object in local 4 of the parameters 0 and 1, does what `between` says, and then keeps the object if
/// parameter 2 is not zero. Local 3 is a function value.
fn kept_if(made: Value, between: Vec<Statement>) -> Function {
    let mut body = vec![passes::define(4, made)];
    body.extend(between);
    let keep = vec![Statement::SetGlobal(GlobalId(0), passes::l(4))];
    body.extend([
        passes::when(2, keep, vec![]),
        Statement::Return(passes::l(2)),
    ]);
    let locals = "part* number wanted step* made* called other* length";
    passes::function("main", 4, locals, body)
}

/// Whether the object is made in the branch.
fn is_later(function: Function) -> bool {
    let program = passes::simplified(vec![function]);
    let text = program.functions.first().unwrap().to_string();
    assert_eq!(text.matches("new").count(), 1, "{text}");
    let branch = text.find("if l2").expect("the branch");
    text.find("new").unwrap() > branch
}

fn call() -> Statement {
    passes::define(5, Value::CallClosure(passes::l(3), vec![passes::l(1)]))
}

// [ARC-11]
#[test]
fn an_object_that_one_branch_uses_is_made_there() {
    assert!(is_later(kept_if(passes::object(0, &[1]), vec![])));
    assert!(is_later(kept_if(passes::object(0, &[0, 1]), vec![])));
    let length = passes::define(7, Value::Length(passes::l(0)));
    assert!(is_later(kept_if(passes::object(0, &[0, 1]), vec![length])));
}

/// The function that is called could let go of a file that the part holds, or change an array in it in its place.
// [ARC-11], [PRG-155]
#[test]
fn an_object_with_an_object_in_it_passes_no_call() {
    assert!(is_later(kept_if(passes::object(0, &[1]), vec![call()])));
    assert!(!is_later(kept_if(passes::object(0, &[0, 1]), vec![call()])));
}

// [ARC-11], [EXP-07]
#[test]
fn an_object_stays_before_what_changes_one_of_its_parts_in_its_place() {
    let push = Value::Runtime(
        RuntimeFunction::ArrayPushOwned,
        vec![passes::l(0), passes::l(1), passes::l(1)],
    );
    let between = vec![
        passes::define(6, push),
        Statement::SetGlobal(GlobalId(0), passes::l(6)),
    ];
    assert!(!is_later(kept_if(passes::object(0, &[0, 1]), between)));
}

// [ARC-11]
#[test]
fn an_object_stays_where_it_is_if_two_places_or_a_loop_use_it() {
    let read = passes::when(
        1,
        vec![Statement::SetGlobal(GlobalId(0), passes::l(4))],
        vec![],
    );
    assert!(!is_later(kept_if(passes::object(0, &[1]), vec![read])));

    let keep = Statement::SetGlobal(GlobalId(0), passes::l(4));
    let leave = passes::when(2, vec![Statement::Break(LabelId(1))], vec![]);
    let call = passes::define(5, Value::CallClosure(passes::l(3), vec![passes::l(1)]));
    let rounds = Statement::Loop(LabelId(1), Block(vec![keep, call, leave]));
    let body = vec![
        passes::define(4, passes::object(0, &[1])),
        rounds,
        Statement::Return(passes::l(2)),
    ];
    let locals = "part* number wanted step* made* called";
    let program = passes::simplified(vec![passes::function("main", 4, locals, body)]);
    let text = program.functions.first().unwrap().to_string();
    assert!(
        text.find("new").unwrap() < text.find("loop").unwrap(),
        "{text}"
    );
}

/// The object has the value that the variable had, and not the one that it gets afterwards.
// [ARC-11]
#[test]
fn an_object_stays_before_a_change_of_a_variable_that_it_has_the_value_of() {
    let set = |value| Statement::Set(passes::l(6), passes::l(value));
    let body = vec![
        Statement::Declare(passes::l(6)),
        passes::when(1, vec![set(1)], vec![set(2)]),
        passes::define(4, passes::object(0, &[6])),
        set(1),
        passes::define(5, Value::CallClosure(passes::l(3), vec![passes::l(6)])),
        passes::when(
            2,
            vec![Statement::SetGlobal(GlobalId(0), passes::l(4))],
            vec![],
        ),
        Statement::Return(passes::l(2)),
    ];
    let locals = "part* number wanted step* made* called variable";
    assert!(!is_later(passes::function("main", 4, locals, body)));
}
