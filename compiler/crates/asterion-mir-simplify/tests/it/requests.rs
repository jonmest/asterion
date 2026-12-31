//! Functions that can panic, in a program that answers requests (PRG-100). A panic ends only its request there, and runs
//! the deferred code on its way, so every call has a check.

use asterion_abi::RuntimeFunction;
use asterion_mir::{Class, Compared, Comparison, Function, GlobalId, Program, Statement, Value};

use crate::passes;

/// `small(n)`: gives back its number, or panics if that is zero.
fn small() -> Function {
    let body = vec![
        passes::when(0, vec![Statement::Return(passes::l(0))], vec![]),
        passes::define(1, passes::object(0, &[0])),
        Statement::Panic(passes::l(1), None),
    ];
    passes::function("small", 1, "n message*", body)
}

/// Calls `small`, and answers requests. `deferred` runs if the call stops.
fn main(deferred: Vec<Statement>) -> Function {
    let mut then = deferred;
    then.push(Statement::Unwind {
        value: passes::l(3),
        signal: passes::l(4),
    });
    let handles = Value::Runtime(
        RuntimeFunction::HttpCallHandler,
        vec![passes::l(1), passes::l(1), passes::l(1)],
    );
    let body = vec![
        passes::define(1, passes::object(0, &[0])),
        passes::define(5, handles),
        passes::define(2, passes::call(1, &[0])),
        Statement::Stopped {
            value: passes::l(3),
            signal: passes::l(4),
            then: asterion_mir::Block(then),
        },
        Statement::Return(passes::l(2)),
    ];
    let locals = "n request* called value signal answered noted";
    passes::function("main", 1, locals, body)
}

/// Deferred code that leaves a trace.
fn noted() -> Vec<Statement> {
    vec![
        passes::define(6, Value::Number(5)),
        Statement::SetGlobal(GlobalId(0), passes::l(6)),
    ]
}

fn text_of(program: &Program) -> String {
    passes::main_of(program)
}

// [PRG-100], [ARC-11]
#[test]
fn a_function_that_can_panic_comes_to_a_call_with_a_check() {
    let program = passes::simplified(vec![main(vec![]), small()]);
    let text = text_of(&program);
    assert!(!text.contains("call f"), "{text}");
    // Without deferred code around the call, the panic leaves by itself, and the counts add what it needs.
    assert!(!text.contains("if stopped"), "{text}");
}

// [PRG-100], [MODE-26]
#[test]
fn its_panic_runs_the_deferred_code_around_the_call() {
    let program = passes::simplified(vec![main(noted()), small()]);
    let text = text_of(&program);
    assert!(!text.contains("call f"), "{text}");
    let after = text.split("ast_panic(").nth(1);
    let after = after.unwrap_or_else(|| panic!("the panic leads nowhere: {text}"));
    let (check, _) = after.split_once("unwind").unwrap();
    assert!(
        check.contains("if stopped") && check.contains("set g0"),
        "{text}"
    );
}

/// Asks whether the stop is for the `handle` with the token in local 7, and ends there if it is, after `before`.
fn for_a_handle(before: Vec<Statement>) -> Vec<Statement> {
    let asked = Value::Compare {
        operator: Comparison::Equal,
        compared: Compared::Word,
        left: passes::l(4),
        right: passes::l(7),
    };
    let mut check = before;
    check.push(passes::define(8, asked));
    check.push(passes::when(
        8,
        vec![Statement::Return(passes::l(3))],
        vec![],
    ));
    check
}

fn with_a_token(check: Vec<Statement>) -> Function {
    let mut main = main(check);
    let token = passes::define(7, Value::Token(Class::Number));
    main.body.0.insert(0, token);
    let mut number = main.locals[0].clone();
    for name in ["token", "is_mine"] {
        name.clone_into(&mut number.name);
        main.locals.push(number.clone());
    }
    main
}

// [PRG-100], [MODE-26], [ARC-26]
#[test]
fn a_panic_passes_a_handle_without_a_question() {
    let program = passes::simplified(vec![with_a_token(for_a_handle(vec![])), small()]);
    let text = text_of(&program);
    assert!(!text.contains("call f"), "{text}");
    assert!(
        text.contains("panic l") && !text.contains("if stopped"),
        "{text}"
    );
}

// [PRG-100], [MODE-26]
#[test]
fn a_panic_does_not_pass_deferred_code_at_a_handle() {
    let program = passes::simplified(vec![with_a_token(for_a_handle(noted())), small()]);
    let text = text_of(&program);
    let after = text.split("ast_panic(").nth(1);
    let after = after.unwrap_or_else(|| panic!("the panic leads nowhere: {text}"));
    assert!(after.contains("set g0"), "{text}");
}

/// The function that frees a list stands between the call and its check. There is one check, not two.
// [PRG-100], [EFF-33]
#[test]
fn a_check_that_comes_a_little_later_is_the_check_of_the_call() {
    let body = vec![
        passes::define(1, passes::object(0, &[0])),
        passes::define(
            2,
            Value::Runtime(
                RuntimeFunction::HttpCallHandler,
                vec![passes::l(1), passes::l(1), passes::l(1)],
            ),
        ),
        passes::define(
            3,
            Value::Runtime(RuntimeFunction::RestsFree, vec![passes::l(1)]),
        ),
        Statement::Stopped {
            value: passes::l(4),
            signal: passes::l(5),
            then: asterion_mir::Block(vec![Statement::Unwind {
                value: passes::l(4),
                signal: passes::l(5),
            }]),
        },
        Statement::Return(passes::l(2)),
    ];
    let waits = passes::function("small", 1, "n made* called freed value signal", body);
    let program = passes::simplified(vec![main(noted()), waits]);
    let text = text_of(&program);
    // The call in `main` itself has none here, and that of the other function has the one that it had.
    assert_eq!(text.matches("ast_http_call_handler").count(), 2, "{text}");
    assert_eq!(text.matches("if stopped").count(), 1, "{text}");
}
