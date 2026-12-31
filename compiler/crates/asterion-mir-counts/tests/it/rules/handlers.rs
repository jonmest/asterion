//! Handlers in locals: each says of which effect it is, and no code gets that of another one or keeps one for longer
//! than its `handle` runs (EFF-08).

use asterion_abi::{HANDLERS, Kind, RuntimeFunction};
use asterion_mir::{
    Block, Convention, Effect, EffectId, Function, FunctionId, Holds, Member, MemberId, Program,
    Statement, Static, StaticField, StaticId, Value,
};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

const NUMBERS: EffectId = EffectId(0);
const TEXTS: EffectId = EffectId(1);
const ANY: EffectId = EffectId(2);
const LOG: EffectId = EffectId(3);

/// The functions of `right`, by their numbers.
const MAIN: usize = 0;
const COUNT: usize = 1;
const CLAUSE: usize = 2;
const MEMBER: usize = 3;
const OUTER: usize = 4;

fn effect(key: &str, declaration: u32, operations: u32) -> Effect {
    Effect {
        key: key.to_owned(),
        declaration,
        operations,
        is_open: key.contains("[T]"),
    }
}

fn holding(mut function: Function, marks: &[(usize, Holds)]) -> Function {
    for (local, holds) in marks {
        function.locals[*local].holds = *holds;
    }
    function
}

fn new(tag: u16, fields: &[u32]) -> Value {
    Value::New {
        tag,
        fields: fields.iter().copied().map(mir::l).collect(),
    }
}

fn closure(function: usize, captured: &[u32]) -> Value {
    let captured = captured.iter().copied().map(mir::l).collect();
    Value::Closure(FunctionId(u32::try_from(function).unwrap()), captured)
}

fn call_closure(closure: u32, arguments: &[u32]) -> Value {
    let arguments = arguments.iter().copied().map(mir::l).collect();
    Value::CallClosure(mir::l(closure), arguments)
}

fn look_up(handlers: u32, key: u32) -> Value {
    Value::Runtime(
        RuntimeFunction::Handler,
        vec![mir::l(handlers), mir::l(key)],
    )
}

/// Makes a handler of `State[i32]`, and gives it to `count` and, through a trait, to `member`.
fn main() -> Function {
    let body = vec![
        mir::define(0, closure(CLAUSE, &[])),
        mir::define(1, new(HANDLERS, &[0, 0])),
        mir::define(2, Value::Static(StaticId(1))),
        mir::define(3, new(HANDLERS, &[2, 1])),
        mir::define(4, mir::call(1, &[3, 1])),
        mir::define(5, Value::Static(StaticId(3))),
        mir::define(6, Value::Field(mir::l(5), 0)),
        mir::define(7, call_closure(6, &[3, 1, 5])),
        mir::ret(7),
    ];
    let locals = "clause* handler* key* handlers* called evidence* member* answer";
    let marks = [
        (1, Holds::Handler(NUMBERS)),
        (6, Holds::Member(MemberId(0))),
    ];
    holding(mir::function("main", 0, locals, body), &marks)
}

/// Gets the handler, performs the second operation, and looks the handler up as well.
fn count() -> Function {
    let body = vec![
        mir::define(2, Value::Field(mir::l(1), 1)),
        mir::define(3, Value::Number(0)),
        mir::define(4, call_closure(2, &[3])),
        mir::define(5, Value::Static(StaticId(1))),
        mir::define(6, look_up(0, 5)),
        mir::define(7, Value::Field(mir::l(6), 0)),
        mir::define(8, call_closure(7, &[3])),
        mir::ret(8),
    ];
    let locals = "handlers handler clause* unit answer key* found* first* other";
    let marks = [(1, Holds::Handler(ANY)), (6, Holds::Handler(NUMBERS))];
    holding(mir::function("count", 2, locals, body), &marks)
}

fn clause() -> Function {
    let body = vec![mir::define(2, Value::Number(7)), mir::ret(2)];
    mir::function("clause", 2, "closure* handlers number", body)
}

fn member() -> Function {
    let body = vec![mir::define(4, mir::call(4, &[1, 2])), mir::ret(4)];
    let mut member = mir::function(
        "member",
        4,
        "closure* handlers handler evidence* called",
        body,
    );
    member.convention = Convention::Member(MemberId(0));
    holding(member, &[(2, Holds::Handler(NUMBERS))])
}

/// Makes a handler of `Log` whose clause performs an operation of `State[i32]`.
fn outer() -> Function {
    let body = vec![
        mir::define(2, closure(5, &[1])),
        mir::define(3, new(HANDLERS, &[2, 0, 1])),
        mir::define(4, Value::Field(mir::l(3), 0)),
        mir::define(5, call_closure(4, &[0])),
        mir::ret(5),
    ];
    let locals = "handlers handler clause* log* write* answer";
    let marks = [(1, Holds::Handler(NUMBERS)), (3, Holds::Handler(LOG))];
    holding(mir::function("outer", 2, locals, body), &marks)
}

fn clause_that_performs() -> Function {
    let body = vec![
        mir::define(2, Value::Field(mir::l(0), 1)),
        mir::define(3, Value::Field(mir::l(2), 0)),
        mir::define(4, call_closure(3, &[1])),
        mir::ret(4),
    ];
    let clause = mir::function("write", 2, "closure* handlers handler get* answer", body);
    holding(clause, &[(2, Holds::Handler(NUMBERS))])
}

fn right() -> Program {
    let functions = vec![
        main(),
        count(),
        clause(),
        member(),
        outer(),
        clause_that_performs(),
    ];
    let mut program = mir::program(functions);
    program.statics = vec![
        Static::Text("hello".to_owned()),
        Static::Text("State[i32]".to_owned()),
        Static::Object {
            kind: Kind::Closure,
            tag: 0,
            fields: vec![StaticField::Code(FunctionId(3))],
        },
        Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields: vec![StaticField::Static(StaticId(2))],
        },
    ];
    program.effects = vec![
        effect("State[i32]", 0, 2),
        effect("State[String]", 0, 2),
        effect("State[T]", 0, 2),
        effect("Log", 1, 1),
    ];
    program.members = vec![Member {
        name: "Show.show".to_owned(),
        handlers: vec![NUMBERS],
    }];
    program
}

fn found(program: &Program, stage: Stage) -> String {
    mir::lines(&asterion_mir_verify::verify(program, stage, Cores::ONE))
}

fn mark(program: &mut Program, function: usize, local: usize, holds: Holds) {
    program.functions[function].locals[local].holds = holds;
}

fn replace(program: &mut Program, function: usize, at: usize, statement: Statement) {
    let Block(statements) = &mut program.functions[function].body;
    statements[at] = statement;
}

/// Checks that the program with a change is refused, with this text.
fn refused(what: &str, change: impl FnOnce(&mut Program)) {
    let mut program = right();
    change(&mut program);
    let found = found(&program, Stage::Lowered);
    assert!(
        found.contains(what),
        "expected `{what}`, found:\n{found}\n{program}"
    );
}

const OTHER: &str = "it is not the handler of the effect that belongs here";
const NO_CLAUSE: &str = "a handler of this effect has no such clause";
const KEPT: &str = "it has a handler without a count, and goes where it could live on";

// [ARC-19], [EFF-08]
#[test]
fn a_program_that_passes_its_handlers_on_is_right() {
    let program = right();
    assert_eq!(found(&program, Stage::Lowered), "");
    // No count changes for a handler that is an argument, or for what is read from it.
    let member = mir::counted(program.clone(), MEMBER);
    assert!(
        !member.contains("dup") && !member.contains("drop"),
        "{member}"
    );
    let outer = mir::counted(program, OUTER);
    assert!(!outer.contains("dup"), "{outer}");
}

// [ARC-19], [EFF-07]
#[test]
fn the_handler_of_another_effect_is_refused_as_an_argument() {
    refused(OTHER, |program| {
        mark(program, COUNT, 1, Holds::Handler(LOG));
    });
    refused(OTHER, |program| mark(program, COUNT, 1, Holds::Value));
    // Two versions of an effect have clauses with other arguments.
    refused(OTHER, |program| {
        mark(program, COUNT, 1, Holds::Handler(TEXTS));
    });
    // The object of handlers instead of the handler.
    let call = mir::define(4, mir::call(1, &[3, 3]));
    refused(OTHER, |program| replace(program, MAIN, 4, call));
}

// [ARC-19], [TYP-31]
#[test]
fn a_call_through_a_trait_passes_the_handlers_that_the_trait_says() {
    refused(OTHER, |program| program.members[0].handlers = vec![TEXTS]);
    refused(OTHER, |program| program.members[0].handlers.clear());
    refused(OTHER, |program| program.members[0].handlers.push(LOG));
    let forgotten = mir::define(7, call_closure(6, &[3, 5]));
    refused(OTHER, |program| replace(program, MAIN, 7, forgotten));
    // Nobody who calls it as an ordinary closure knows that it needs the handler.
    refused(OTHER, |program| mark(program, MAIN, 6, Holds::Value));
    refused(OTHER, |program| {
        program.functions[MEMBER].convention = Convention::Code;
        let member = mir::define(6, Value::Static(StaticId(2)));
        replace(program, MAIN, 6, member);
    });
}

// [ARC-19], [EFF-07]
#[test]
fn a_lookup_gives_the_handler_of_its_key() {
    refused(OTHER, |program| {
        mark(program, COUNT, 6, Holds::Handler(TEXTS));
    });
    refused(OTHER, |program| mark(program, COUNT, 6, Holds::Value));
    let key = mir::define(5, Value::Static(StaticId(0)));
    refused(OTHER, |program| replace(program, COUNT, 3, key));
    // The same for the object of handlers, where the next lookup would find it.
    let key = mir::define(2, Value::Static(StaticId(0)));
    refused(KEPT, |program| replace(program, MAIN, 2, key));
}

// [ARC-19], [EFF-39]
#[test]
fn an_operation_calls_a_clause_of_its_effect() {
    let beyond = mir::define(2, Value::Field(mir::l(1), 2));
    refused(NO_CLAUSE, |program| replace(program, COUNT, 0, beyond));
    let too_few = mir::define(1, new(HANDLERS, &[0]));
    refused(NO_CLAUSE, |program| replace(program, MAIN, 1, too_few));
    // The handler that a clause captured is no clause.
    let around = mir::define(4, Value::Field(mir::l(3), 2));
    refused(NO_CLAUSE, |program| replace(program, OUTER, 2, around));
}

// [ARC-19], [EFF-11]
#[test]
fn a_clause_captures_the_handler_that_its_code_reads() {
    refused(OTHER, |program| mark(program, 5, 2, Holds::Handler(LOG)));
    let handlers = mir::define(2, closure(5, &[0]));
    refused(OTHER, |program| replace(program, OUTER, 0, handlers));
}

// [ARC-19], [ARC-14]
#[test]
fn nothing_that_can_live_on_keeps_a_handler() {
    let in_an_object = mir::define(3, new(0, &[2, 0, 1]));
    refused(KEPT, |program| {
        mark(program, OUTER, 3, Holds::Value);
        replace(program, OUTER, 1, in_an_object);
    });
    refused(KEPT, |program| replace(program, OUTER, 4, mir::ret(1)));
    // A closure that has one is as bad as the handler itself.
    refused(KEPT, |program| replace(program, OUTER, 4, mir::ret(2)));
    let in_an_array = mir::define(4, Value::Array(vec![mir::l(2)]));
    refused(KEPT, |program| replace(program, OUTER, 2, in_an_array));
    let given_away = mir::define(5, call_closure(4, &[2]));
    refused(KEPT, |program| replace(program, OUTER, 3, given_away));
}
