//! Handlers from the caller that go into an object of handlers for another function.

use asterion_abi::{HANDLERS, RuntimeFunction};
use asterion_mir::{Statement, Value};

use crate::mir;

/// Looks up handlers in parameter 0, puts them into an object of handlers in local 3, and that one into another one in
/// local 4. Then come `ends`.
fn further_in(ends: Vec<Statement>) -> String {
    let handlers = |fields: &[u32]| Value::New {
        tag: HANDLERS,
        fields: fields.iter().map(|field| mir::l(*field)).collect(),
    };
    let look_up = Value::Runtime(RuntimeFunction::CalleeHandlers, vec![mir::l(0), mir::l(1)]);
    let mut body = vec![
        mir::define(1, mir::static_text()),
        mir::define(2, look_up),
        mir::define(3, handlers(&[1, 2])),
        mir::define(4, handlers(&[1, 3])),
    ];
    body.extend(ends);
    let locals = "handlers key outer* inner* innermost* result kept*";
    let function = mir::function("main", 1, locals, body);
    let called = mir::function(
        "called",
        1,
        "handlers number",
        vec![mir::define(1, Value::Number(7)), mir::ret(1)],
    );
    mir::counted(mir::program(vec![function, called]), 0)
}

fn call() -> Statement {
    mir::define(5, mir::call(1, &[4]))
}

// [ARC-14], [EFF-08]
#[test]
fn handlers_that_only_go_further_in_need_no_count() {
    let text = further_in(vec![call(), mir::ret(5)]);
    assert!(!text.contains("dup"), "{text}");
    assert!(
        text.contains("outer (number, kept by the caller)"),
        "{text}"
    );
}

/// Whoever has the object later has to have the handlers as well.
// [ARC-14], [EFF-08]
#[test]
fn handlers_in_an_object_that_lives_on_have_a_count() {
    let ordinary = Value::New {
        tag: 0,
        fields: vec![mir::l(4)],
    };
    for ends in [
        vec![call(), mir::ret(4)],
        vec![call(), mir::ret(2)],
        vec![mir::define(6, Value::Array(vec![mir::l(4)])), mir::ret(6)],
        vec![mir::define(6, ordinary), call(), mir::ret(5)],
        vec![mir::define(6, Value::Copy(mir::l(3))), call(), mir::ret(6)],
    ] {
        let text = further_in(ends);
        assert!(text.contains("dup l2"), "{text}");
    }
}
