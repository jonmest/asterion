//! A handler that a lookup finds needs no count for as long as the object of handlers is there that keeps it.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Class, Function, LocalId, Statement, Value};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

/// Looks a handler up in handlers that the function made, and gives it to another function.
fn looking_up() -> Function {
    mir::function(
        "main",
        0,
        "key handlers* handler* result",
        vec![
            mir::define(0, mir::static_text()),
            mir::define(1, Value::Array(vec![])),
            mir::define(2, look_up(1, 0)),
            mir::define(3, mir::call(1, &[2])),
            mir::ret(3),
        ],
    )
}

fn look_up(handlers: u32, key: u32) -> Value {
    let arguments = vec![mir::l(handlers), mir::l(key)];
    Value::Runtime(RuntimeFunction::RowHandlers, arguments)
}

fn taking() -> Function {
    let body = vec![mir::define(1, Value::Length(mir::l(0))), mir::ret(1)];
    mir::function("taking", 1, "handler* length", body)
}

fn found(functions: Vec<Function>) -> String {
    mir::lines(&asterion_mir_verify::verify(
        &mir::program(functions),
        Stage::Counted,
        Cores::ONE,
    ))
}

fn is_drop_of(statement: &Statement, local: LocalId) -> bool {
    matches!(statement, Statement::Drop(dropped) if *dropped == local)
}

// [ARC-14], [ARC-19]
#[test]
fn a_handler_that_was_looked_up_has_no_count() {
    let main = mir::counted(mir::program(vec![looking_up(), taking()]), 0);
    assert!(!main.contains("dup") && !main.contains("drop l2"), "{main}");
    // The handlers stay until the handler was used.
    let places = ["l3 = call f1", "drop l1"];
    let places = places.map(|text| main.find(text).unwrap_or_else(|| panic!("{text}: {main}")));
    assert!(places.is_sorted(), "{main}");
}

// [ARC-14]
#[test]
fn a_handler_from_handlers_of_the_caller_has_no_count_either() {
    let mut main = looking_up();
    main.parameters = vec![mir::l(1)];
    main.locals[1].class = Class::Number;
    main.body.0.remove(1);
    let main = mir::counted(mir::program(vec![main, taking()]), 0);
    assert!(!main.contains("dup") && !main.contains("drop"), "{main}");
}

// [ARC-14]
#[test]
fn a_handler_that_goes_into_an_object_gets_a_count() {
    let mut main = looking_up();
    main.body.0[3] = mir::define(3, Value::Array(vec![mir::l(2)]));
    main.locals[3].class = Class::Object;
    let main = mir::counted(mir::program(vec![main]), 0);
    assert!(main.contains("dup l2"), "{main}");
}

// [ARC-19]
#[test]
fn a_handler_is_not_used_after_its_handlers_are_gone() {
    let program = mir::program(vec![looking_up(), taking()]);
    let mut counted = asterion_mir_counts::add_counts(program, Cores::ONE).functions;
    assert_eq!(found(counted.clone()), "");
    let body = &mut counted[0].body.0;
    let last = body
        .iter()
        .position(|statement| is_drop_of(statement, mir::l(1)));
    let drop = body.remove(last.unwrap());
    let call = |statement: &Statement| matches!(statement, Statement::Let(_, Value::Call(..)));
    let call = body.iter().position(call).unwrap();
    body.insert(call, drop);
    let found = found(counted);
    assert!(
        found.contains("local l2 `handler`") && found.contains("l1"),
        "{found}"
    );
}

// [ARC-19]
#[test]
fn nobody_lets_go_of_a_handler_that_was_only_looked_up() {
    let program = mir::program(vec![looking_up(), taking()]);
    let mut counted = asterion_mir_counts::add_counts(program, Cores::ONE).functions;
    let body = &mut counted[0].body.0;
    let call = |statement: &Statement| matches!(statement, Statement::Let(_, Value::Call(..)));
    let call = body.iter().position(call).unwrap();
    body.insert(call + 1, mir::release(2));
    let found = found(counted);
    assert!(found.contains("local l2 `handler`"), "{found}");
}
