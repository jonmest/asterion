//! Numbers where code reads an object: in arguments, in what a closure captures, and in results.

use asterion_abi::{Kind, RuntimeFunction};
use asterion_mir::{
    Class, Convention, Function, FunctionId, Holds, Member, MemberId, Program, Statement, Static,
    StaticField, StaticId, Taken, TypeBit, Value,
};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

const NUMBER: &str = "it is a number, and the code that gets it takes it for an object";
const COUNT: &str = "it does not get as many values as its function takes";

fn closure(function: u32, captured: &[u32]) -> Value {
    let captured = captured.iter().copied().map(mir::l).collect();
    Value::Closure(FunctionId(function), captured)
}

fn call_closure(closure: u32, arguments: &[u32]) -> Value {
    let arguments = arguments.iter().copied().map(mir::l).collect();
    Value::CallClosure(mir::l(closure), arguments)
}

/// Reads the length of an array that it gets.
fn length() -> Function {
    let body = vec![mir::define(1, Value::Length(mir::l(0))), mir::ret(1)];
    mir::function("length", 1, "items* length", body)
}

/// The code of a closure that captured an array and a number.
fn code() -> Function {
    let body = vec![
        mir::define(1, Value::Field(mir::l(0), 1)),
        mir::define(2, Value::Field(mir::l(0), 2)),
        mir::define(3, mir::call(1, &[1])),
        mir::ret(3),
    ];
    mir::function("code", 1, "closure* items* number length", body)
}

/// Makes the closure of `code` and calls it.
fn main() -> Function {
    let body = vec![
        mir::define(0, Value::Array(vec![])),
        mir::define(1, Value::Number(3)),
        mir::define(2, closure(2, &[0, 1])),
        mir::define(3, call_closure(2, &[])),
        mir::define(4, mir::call(1, &[0])),
        mir::ret(4),
    ];
    mir::function("main", 0, "items* number closure* called length", body)
}

fn functions() -> Vec<Function> {
    vec![main(), length(), code()]
}

fn found(program: &Program) -> String {
    mir::lines(&asterion_mir_verify::verify(
        program,
        Stage::Lowered,
        Cores::ONE,
    ))
}

fn accepted(program: &Program) {
    assert_eq!(found(program), "", "{program}");
}

fn refused(program: &Program, local: &str, what: &str) {
    let found = found(program);
    assert!(
        found.contains(what) && found.contains(local),
        "expected `{what}` about {local}, found:\n{found}\n{program}"
    );
}

/// The program with another statement in `main`.
fn with(at: usize, statement: Statement) -> Program {
    let mut functions = functions();
    functions[0].body.0[at] = statement;
    mir::program(functions)
}

// [ARC-19]
#[test]
fn objects_and_numbers_that_go_where_they_belong_are_right() {
    accepted(&mir::program(functions()));
}

// [ARC-19]
#[test]
fn a_number_as_an_argument_for_an_object_is_refused() {
    refused(&with(4, mir::define(4, mir::call(1, &[1]))), "l1", NUMBER);
}

// [ARC-19]
#[test]
fn a_number_that_a_closure_captured_for_an_object_is_refused() {
    let turned = mir::define(2, closure(2, &[1, 0]));
    refused(&with(2, turned), "l1", NUMBER);
}

// [ARC-19]
#[test]
fn a_call_and_a_closure_have_as_many_values_as_the_function_takes() {
    refused(&with(4, mir::define(4, mir::call(1, &[]))), "l4", COUNT);
    refused(&with(4, mir::define(4, mir::call(1, &[0, 1]))), "l4", COUNT);
    refused(&with(2, mir::define(2, closure(2, &[0]))), "l2", COUNT);
    let too_many = mir::define(3, call_closure(2, &[1]));
    refused(&with(3, too_many), "l3", COUNT);
}

/// A function without counts for what it gets, which passes it on to `length`, as a function that is a value does.
fn passing(name: &str) -> Function {
    let body = vec![mir::define(1, mir::call(1, &[0])), mir::ret(1)];
    mir::function(name, 1, "items length", body)
}

// [ARC-19]
#[test]
fn an_object_that_somebody_else_keeps_goes_through_a_local_without_counts() {
    let mut functions = functions();
    functions.push(passing("passing"));
    functions[0].body.0[4] = mir::define(4, mir::call(3, &[0]));
    accepted(&mir::program(functions.clone()));
    // The text of a static object is never let go of, so its local needs no count.
    functions[0].locals[0].class = Class::Number;
    functions[0].body.0[0] = mir::define(0, mir::static_text());
    accepted(&mir::program(functions));
}

// [ARC-19]
#[test]
fn a_number_is_found_after_it_went_through_other_functions() {
    let mut functions = functions();
    functions.push(passing("passing"));
    functions[0].body.0[4] = mir::define(4, mir::call(3, &[1]));
    refused(
        &mir::program(functions),
        "in f3 `passing`, local l0",
        NUMBER,
    );
}

/// Captures its parameter in a closure of `code`, whatever it is.
fn capturing() -> Function {
    let body = vec![
        mir::define(1, closure(2, &[0, 0])),
        mir::define(2, call_closure(1, &[])),
        mir::ret(2),
    ];
    mir::function("capturing", 1, "items closure* length", body)
}

// [ARC-19]
#[test]
fn a_number_is_found_that_a_function_got_and_a_closure_captured() {
    let mut functions = functions();
    functions.push(capturing());
    functions[0].body.0[4] = mir::define(4, mir::call(3, &[1]));
    refused(
        &mir::program(functions),
        "in f3 `capturing`, local l0",
        NUMBER,
    );
}

// [ARC-19]
#[test]
fn a_function_that_gets_the_closure_of_another_one_reads_what_that_captured() {
    let entry = || {
        let body = vec![mir::define(1, mir::call(2, &[0])), mir::ret(1)];
        mir::function("entry", 1, "closure* called", body)
    };
    let mut functions = functions();
    functions.push(entry());
    functions[0].body.0[2] = mir::define(2, closure(3, &[0, 1]));
    accepted(&mir::program(functions.clone()));
    functions[0].body.0[2] = mir::define(2, closure(3, &[1, 0]));
    refused(&mir::program(functions.clone()), "local l1", NUMBER);
    functions[0].body.0[2] = mir::define(2, closure(3, &[0]));
    refused(&mir::program(functions), "local l2", COUNT);
}

// [ARC-19]
#[test]
fn a_closure_that_is_a_part_of_the_program_has_what_its_code_reads() {
    let with = |captured: &[StaticField]| {
        let mut program = with(2, mir::define(2, Value::Static(StaticId(1))));
        let code = StaticField::Code(FunctionId(2));
        program.statics.push(Static::Object {
            kind: Kind::Closure,
            tag: 0,
            fields: [code].iter().chain(captured).copied().collect(),
        });
        program
    };
    let text = StaticField::Static(StaticId(0));
    accepted(&with(&[text, StaticField::Number(3)]));
    let turned = with(&[StaticField::Number(3), text]);
    refused(&turned, "local l2", NUMBER);
    refused(&with(&[text]), "local l2", COUNT);
}

// [ARC-19], [TYP-31]
#[test]
fn a_call_through_a_trait_gives_what_each_implementation_reads() {
    let mut functions = functions();
    let body = vec![mir::define(2, mir::call(1, &[1])), mir::ret(2)];
    let mut member = mir::function("member", 2, "closure* items* length", body);
    member.convention = Convention::Member(MemberId(0));
    functions.push(member);
    // The object of an implementation comes as an argument.
    let body = vec![
        mir::define(2, Value::Field(mir::l(0), 0)),
        mir::define(3, call_closure(2, &[1])),
        mir::ret(3),
    ];
    let mut caller = mir::function("caller", 2, "evidence* items* member* length", body);
    caller.locals[2].holds = Holds::Member(MemberId(0));
    functions.push(caller);
    let mut program = mir::program(functions);
    program.members = vec![Member {
        name: "Sized.size".to_owned(),
        handlers: Vec::new(),
    }];
    accepted(&program);
    let caller = &mut program.functions[4];
    caller.locals[1].class = Class::Number;
    caller.parameters.truncate(1);
    caller.body.0.insert(0, mir::define(1, Value::Number(0)));
    refused(&program, "in f4 `caller`, local l1", NUMBER);
    let caller = &mut program.functions[4];
    caller.body.0[2] = mir::define(3, call_closure(2, &[]));
    refused(&program, "in f4 `caller`, local l3", COUNT);
}

/// A generic function: `types` says whether the item is an object.
fn generic() -> Function {
    let body = vec![mir::ret(1)];
    let mut generic = mir::function("generic", 2, "types item*", body);
    let types = mir::l(0);
    generic.locals[1].class = Class::Unknown { types, bit: 0 };
    generic
}

// [ARC-19], [TYP-31]
#[test]
fn a_generic_function_gets_what_the_word_about_its_types_says() {
    let calling = |bit: TypeBit, argument: u32| {
        let mut functions = functions();
        functions.push(generic());
        let main = &mut functions[0];
        main.locals[3].class = Class::Number;
        main.body.0[3] = mir::define(3, Value::Types(vec![bit]));
        let arguments = vec![mir::l(3), mir::l(argument)];
        main.locals[4].class = if argument == 0 {
            Class::Object
        } else {
            Class::Number
        };
        let call = Value::Call(FunctionId(3), arguments, Taken::NOTHING);
        main.body.0[4] = mir::define(4, call);
        mir::program(functions)
    };
    accepted(&calling(TypeBit::Object, 0));
    accepted(&calling(TypeBit::Closing, 0));
    accepted(&calling(TypeBit::Number, 1));
    refused(&calling(TypeBit::Object, 1), "local l1", NUMBER);
    refused(&calling(TypeBit::Closing, 1), "local l1", NUMBER);
}

// [ARC-19]
#[test]
fn a_function_that_gives_back_numbers_gives_no_object() {
    let mut functions = functions();
    let body = vec![mir::define(0, Value::Number(0)), mir::ret(0)];
    functions.push(mir::function("nothing", 0, "number", body));
    functions[0].locals[4].class = Class::Object;
    functions[0].body.0[4] = mir::define(4, mir::call(3, &[]));
    refused(&mir::program(functions), "local l4", NUMBER);
}

// [ARC-19]
#[test]
fn the_runtime_library_gets_as_many_values_as_it_takes_and_objects_where_it_reads_them() {
    let runtime = |function: RuntimeFunction, arguments: &[u32]| {
        let arguments = arguments.iter().copied().map(mir::l).collect();
        with(4, mir::define(4, Value::Runtime(function, arguments)))
    };
    let hash = RuntimeFunction::HashText;
    accepted(&runtime(hash, &[0]));
    refused(&runtime(hash, &[1]), "local l1", NUMBER);
    refused(&runtime(hash, &[]), "local l4", COUNT);
    // What goes into a cell can be a number.
    let swap = RuntimeFunction::CellSwap;
    accepted(&runtime(swap, &[0, 1]));
}

// [ARC-19]
#[test]
fn nothing_is_read_from_a_number() {
    for value in [
        Value::Field(mir::l(1), 0),
        Value::Length(mir::l(1)),
        Value::Tag(mir::l(1)),
        call_closure(1, &[]),
    ] {
        refused(&with(4, mir::define(4, value)), "local l1", NUMBER);
    }
}

// [ARC-19]
#[test]
fn a_number_is_no_new_value_of_a_local_with_an_object() {
    let mut functions = functions();
    let body = vec![
        mir::declare(1),
        mir::set(1, 0),
        mir::define(2, mir::call(1, &[1])),
        mir::ret(2),
    ];
    functions.push(mir::function("setting", 1, "given items* length", body));
    functions[0].body.0[4] = mir::define(4, mir::call(3, &[1]));
    let program = mir::program(functions);
    refused(&program, "in f3 `setting`, local l0", NUMBER);
    let mut copied = with(4, mir::define(4, Value::Copy(mir::l(1))));
    copied.functions[0].locals[4].class = Class::Object;
    refused(&copied, "local l1", NUMBER);
}

/// The value of a stop is zero where the signal says that another `handle` ends. Code that came to a call can give it to
/// the result of this one, after a comparison that never holds.
// [ARC-19], [ARC-26]
#[test]
fn a_number_that_a_function_makes_can_be_set_where_its_signal_forbids_it() {
    let mut program = mir::program(functions());
    let main = &mut program.functions[0];
    main.locals[3].class = Class::Object;
    main.body.0[3] = mir::declare(3);
    main.body
        .0
        .insert(4, mir::when(1, vec![mir::set(3, 1)], vec![mir::set(3, 0)]));
    accepted(&program);
}

// [ARC-19]
#[test]
fn a_number_where_the_code_never_comes_does_no_harm() {
    let after = |leaves: bool| {
        let mut functions = functions();
        let round = if leaves { mir::leave(0) } else { mir::ret(0) };
        let body = vec![
            mir::define(0, Value::Number(0)),
            mir::declare(1),
            mir::repeat(0, vec![round]),
            mir::set(1, 0),
            mir::define(2, mir::call(1, &[0])),
            mir::ret(2),
        ];
        functions.push(mir::function("looping", 0, "number items* length", body));
        mir::program(functions)
    };
    accepted(&after(false));
    refused(&after(true), "in f3 `looping`, local l0", NUMBER);
}

// [ARC-19]
#[test]
fn a_variable_that_changes_says_nothing() {
    // On one way it is a number that nobody reads, on the other one an object that somebody else keeps.
    let mut program = mir::program(functions());
    let main = &mut program.functions[0];
    main.locals[3].class = Class::Number;
    main.body.0[3] = mir::declare(3);
    main.body.0.insert(4, mir::set(3, 1));
    main.body.0[5] = mir::define(4, mir::call(1, &[3]));
    accepted(&program);
}
