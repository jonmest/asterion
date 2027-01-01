//! Loops whose variable holds a function that gives the next one, as a stream does. The check of MIR runs on each result.

use asterion_mir::{
    Block, Class, Function, FunctionId, LabelId, Operator, Statement, Taken, Unfit, Value,
};

use crate::passes;

const NEXT: LabelId = LabelId(0);

fn closure(function: u32, captured: u32) -> Value {
    Value::Closure(FunctionId(function), vec![passes::l(captured)])
}

fn sum(left: u32, right: u32) -> Value {
    Value::Arithmetic {
        operator: Operator::Add,
        number: asterion_abi::NumberType::I64,
        left: passes::l(left),
        right: passes::l(right),
        unfit: Unfit::Panics(None),
    }
}

/// A step: it gives a number and the next step, which is a closure of the function `next`.
fn step(name: &str, next: u32) -> Function {
    passes::function(
        name,
        2,
        "closure* one had now rest* found*",
        vec![
            passes::define(2, Value::Field(passes::l(0), 1)),
            passes::define(3, sum(2, 1)),
            passes::define(4, closure(next, 3)),
            passes::define(5, passes::object(0, &[3, 4])),
            Statement::Return(passes::l(5)),
        ],
    )
}

/// `loop { found = step(1); if found.0 { <early> }; step = found.1 }`, where `step` begins as a closure of the function 1.
fn main_with(early: Vec<Statement>) -> Vec<Function> {
    let calls = Value::CallClosure(passes::l(4), vec![passes::l(2)]);
    let round = vec![
        passes::define(4, Value::Copy(passes::l(3))),
        passes::define(5, calls),
        passes::define(6, Value::Field(passes::l(5), 0)),
        passes::when(0, vec![Statement::Return(passes::l(6))], vec![]),
        passes::when(6, early, vec![]),
        passes::define(7, Value::Field(passes::l(5), 1)),
        Statement::Set(passes::l(3), passes::l(7)),
    ];
    let main = passes::function(
        "main",
        1,
        "ends first* one step* called* found* number rest* other*",
        vec![
            passes::define(2, Value::Number(1)),
            passes::define(1, closure(1, 0)),
            Statement::Declare(passes::l(3)),
            Statement::Set(passes::l(3), passes::l(1)),
            Statement::Loop(NEXT, Block(round)),
        ],
    );
    vec![main, step("counts", 1), step("changes", 1)]
}

fn simplified(functions: Vec<Function>) -> String {
    let program = passes::simplified(functions);
    program.functions.first().unwrap().to_string()
}

// [TYP-84], [ARC-11]
#[test]
fn a_loop_whose_steps_come_from_one_place_makes_none_of_them() {
    let text = simplified(main_with(vec![]));
    assert!(!text.contains("closure"), "{text}");
    assert!(!text.contains("new"), "{text}");
}

// [TYP-84]
#[test]
fn a_step_from_another_place_in_only_one_branch_changes_nothing() {
    let early = vec![
        passes::define(8, closure(2, 6)),
        Statement::Set(passes::l(3), passes::l(8)),
        Statement::Continue(NEXT),
    ];
    let text = simplified(main_with(early));
    assert!(text.contains("call closure"), "{text}");
}

// [TYP-84]
#[test]
fn a_step_from_the_caller_changes_nothing() {
    let mut functions = main_with(vec![
        Statement::Set(passes::l(3), passes::l(9)),
        Statement::Continue(NEXT),
    ]);
    let main = functions.first_mut().unwrap();
    let mut given = main.locals.first().unwrap().clone();
    given.class = Class::Object;
    main.locals.push(given);
    main.parameters.push(passes::l(9));
    main.taken = Taken::NOTHING;
    let text = simplified(functions);
    assert!(text.contains("call closure"), "{text}");
}

// [TYP-84]
#[test]
fn a_step_that_an_early_end_of_the_round_makes_in_the_same_place_is_known() {
    let early = vec![
        passes::define(8, closure(1, 6)),
        Statement::Set(passes::l(3), passes::l(8)),
        Statement::Continue(NEXT),
    ];
    let text = simplified(main_with(early));
    assert!(!text.contains("closure"), "{text}");
}
