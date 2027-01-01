//! A local that is marked as kept by the caller has no count, and the check proves for each that it needs none.

use asterion_abi::{HANDLERS, RuntimeFunction};
use asterion_mir::{Class, Function, Holds, Statement, Taken, Value};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

/// The locals of each function here. Those from `list` to `next` are marked.
const LOCALS: &str = "wanted list rest next other* length";

/// A function whose locals 1 to 3 are marked, with a walk along the parameter 1 before `last`.
fn walk(last: Vec<Statement>) -> Function {
    let mut body = vec![
        mir::define(2, Value::Copy(mir::l(1))),
        mir::define(3, Value::Field(mir::l(2), 1)),
        mir::set(2, 3),
    ];
    body.extend(last);
    let mut function = mir::function("walk", 2, LOCALS, body);
    for local in function.locals.iter_mut().skip(1).take(3) {
        local.holds = Holds::Kept;
    }
    function
}

fn length_of(local: u32) -> Vec<Statement> {
    vec![mir::define(5, Value::Length(mir::l(local))), mir::ret(5)]
}

fn found(function: Function) -> String {
    let program = mir::program(vec![function]);
    let found = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    mir::lines(&found)
}

fn is_refused(function: Function, local: &str) {
    let found = found(function);
    let is_named = found.contains(local) && found.contains("because the caller keeps its value");
    assert!(is_named, "{found}");
}

/// What was read from the variable stays when it goes on.
// [ARC-19]
#[test]
fn a_walk_through_what_the_caller_keeps_is_right() {
    assert_eq!(found(walk(length_of(3))), "");
    assert_eq!(found(walk(length_of(2))), "");
}

// [ARC-19]
#[test]
fn a_kept_value_that_somebody_takes_over_is_refused() {
    is_refused(walk(vec![mir::ret(2)]), "`rest`");
    let array = vec![
        mir::define(4, Value::Array(vec![mir::l(3)])),
        mir::release(4),
        mir::ret(0),
    ];
    is_refused(walk(array), "`next`");
    let mut set = vec![mir::declare(4), mir::set(4, 3), mir::release(4)];
    set.push(mir::ret(0));
    is_refused(walk(set), "`next`");
    let mut further = walk(vec![Statement::Further(vec![mir::l(3)]), mir::ret(0)]);
    further.further = vec![Class::Object];
    is_refused(further, "`next`");
}

// [ARC-19]
#[test]
fn a_new_value_that_is_marked_as_kept_is_refused() {
    let mut new = vec![mir::define(4, mir::join(1, 1)), mir::set(2, 4)];
    new.extend(length_of(2));
    is_refused(walk(new), "`other`");
}

/// The caller does not keep what the function takes over.
// [ARC-19]
#[test]
fn a_parameter_that_is_taken_over_is_not_kept() {
    let mut function = walk(length_of(2));
    function.taken = Taken::NOTHING.and(1);
    is_refused(function, "`list`");
}

/// The caller keeps the handlers only until the function ends.
// [ARC-19], [EFF-08]
#[test]
fn an_object_with_kept_handlers_in_it_that_lives_on_is_refused() {
    let with_handlers = |ends: Vec<Statement>| {
        let look_up = Value::Runtime(RuntimeFunction::CalleeHandlers, vec![mir::l(0), mir::l(1)]);
        let mut body = vec![
            mir::define(1, mir::static_text()),
            mir::define(2, look_up),
            mir::define(
                3,
                Value::New {
                    tag: HANDLERS,
                    fields: vec![mir::l(1), mir::l(2)],
                },
            ),
        ];
        body.extend(ends);
        let mut function =
            mir::function("main", 1, "handlers key outer inner* array* number", body);
        if let Some(outer) = function.locals.get_mut(2) {
            outer.holds = Holds::Kept;
        }
        function
    };
    let number = || mir::define(5, Value::Number(1));
    let right = with_handlers(vec![mir::release(3), number(), mir::ret(5)]);
    assert_eq!(found(right), "");
    is_refused(with_handlers(vec![mir::ret(3)]), "`inner`");
    let array = mir::define(4, Value::Array(vec![mir::l(3)]));
    let array = with_handlers(vec![array, mir::release(4), number(), mir::ret(5)]);
    is_refused(array, "`inner`");
    let ordinary = Value::New {
        tag: 0,
        fields: vec![mir::l(3)],
    };
    let ordinary = vec![
        mir::define(4, ordinary),
        mir::release(4),
        number(),
        mir::ret(5),
    ];
    is_refused(with_handlers(ordinary), "`inner`");
}
