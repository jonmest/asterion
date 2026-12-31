//! The turns of handlers, which a program without tasks does not need.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Statement, Value};

use crate::passes;

fn runtime(function: RuntimeFunction, arguments: &[u32]) -> Value {
    Value::Runtime(
        function,
        arguments.iter().map(|local| passes::l(*local)).collect(),
    )
}

/// How many calls about turns are left of a function that takes a turn and gives it back, after `before`.
fn turns_after(before: Vec<Statement>) -> usize {
    let mut body = before;
    body.extend([
        passes::define(4, runtime(RuntimeFunction::TurnNew, &[])),
        passes::define(5, runtime(RuntimeFunction::TurnTake, &[4])),
        passes::define(6, Value::CallClosure(passes::l(0), vec![passes::l(1)])),
        passes::define(7, runtime(RuntimeFunction::TurnGive, &[4])),
        Statement::Return(passes::l(6)),
    ]);
    let locals = "code* handlers key* done turn* taken called given";
    let program = passes::simplified(vec![passes::function("main", 3, locals, body)]);
    program
        .functions
        .first()
        .unwrap()
        .to_string()
        .matches("ast_turn")
        .count()
}

// [EFF-33]
#[test]
fn only_a_program_that_can_hand_handlers_to_a_task_has_turns() {
    assert_eq!(turns_after(vec![]), 0);
    let opens = runtime(RuntimeFunction::AsyncScope, &[0, 1, 2, 1]);
    assert_eq!(turns_after(vec![passes::define(3, opens)]), 3);
}

/// Each function that could make two tasks use one handler, so that a new one is not forgotten: it needs a parameter
/// with this name.
// [EFF-33]
#[test]
fn what_hands_on_handlers_is_known_by_its_parameters() {
    let all = RuntimeFunction::ALL.iter();
    let names = all.filter(|function| function.hands_on_handlers());
    let names: Vec<&str> = names.map(|function| function.name()).collect();
    assert_eq!(
        names,
        [
            "ast_async_scope",
            "ast_async_check",
            "ast_async_timeout",
            "ast_async_simulate",
            "ast_with_system",
            "ast_async_chance",
            "ast_async_locked",
            "ast_async_locked_now",
            "ast_http_call_handler",
            "ast_grpc_call_handler",
        ]
    );
}
