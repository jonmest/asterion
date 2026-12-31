//! What the program makes and hands on, but never reads. The functions here call themselves, so that their code does not
//! come to their calls.

use asterion_abi::RuntimeFunction;
use asterion_mir::{
    Class, Function, FunctionId, GlobalId, Holds, Program, Statement, Taken, TypeBit, Value,
};

use crate::passes;

fn text_of(program: &Program, name: &str) -> String {
    let mut functions = program.functions.iter();
    let found = functions.find(|function| function.name == name);
    found
        .unwrap_or_else(|| panic!("no {name} in {program}"))
        .to_string()
}

/// `name(n, value)`: calls itself with one less until `n` is zero, and gives back what `last` computes in local 6.
fn repeating(id: u32, name: &str, last: Value) -> Function {
    let again = vec![
        passes::define(3, Value::Number(1)),
        passes::define(4, wrapping_less(0, 3)),
        passes::define(5, passes::call(id, &[4, 1])),
        Statement::Return(passes::l(5)),
    ];
    let end = vec![passes::define(6, last), Statement::Return(passes::l(6))];
    let body = vec![passes::when(0, again, end)];
    passes::function(name, 2, "n value* unused one less called result", body)
}

fn wrapping_less(left: u32, right: u32) -> Value {
    Value::Wrapping {
        operator: asterion_mir::Operator::Subtract,
        number: asterion_abi::NumberType::I64,
        left: passes::l(left),
        right: passes::l(right),
    }
}

/// Makes an object with its parameter, and calls function 1 with it.
fn main() -> Function {
    let body = vec![
        passes::define(1, passes::object(0, &[0])),
        passes::define(2, passes::call(1, &[0, 1])),
        Statement::Return(passes::l(2)),
    ];
    passes::function("main", 1, "n made* result", body)
}

// [ARC-11]
#[test]
fn an_object_that_functions_only_pass_on_is_never_made() {
    let unread = passes::simplified(vec![
        main(),
        repeating(1, "passes", Value::Copy(passes::l(0))),
    ]);
    let text = text_of(&unread, "main");
    assert!(!text.contains("new"), "{text}");
    let read = passes::simplified(vec![
        main(),
        repeating(1, "passes", Value::Field(passes::l(1), 0)),
    ]);
    let text = text_of(&read, "main");
    assert!(text.contains("new 0 {l0}"), "{text}");
}

// [ARC-11]
#[test]
fn an_object_is_made_if_only_the_last_of_several_functions_reads_it() {
    let read = |last: Value| {
        let mut first = repeating(1, "first", passes::call(2, &[0, 1]));
        first.locals[6].name = "called".to_owned();
        text_of(
            &passes::simplified(vec![main(), first, repeating(2, "second", last)]),
            "main",
        )
    };
    assert!(!read(Value::Copy(passes::l(0))).contains("new"));
    assert!(read(Value::Tag(passes::l(1))).contains("new"));
}

/// `makes(n, value)`: a closure of function `code` with the number and the value, for a function that keeps it.
fn capturing(code: u32) -> Function {
    let body = vec![
        passes::define(1, passes::object(0, &[0])),
        passes::define(
            2,
            Value::Closure(FunctionId(code), vec![passes::l(0), passes::l(1)]),
        ),
        Statement::Return(passes::l(2)),
    ];
    passes::function("main", 1, "n made* closure*", body)
}

fn code(field: u32, class: &str) -> Function {
    let body = vec![
        passes::define(1, Value::Field(passes::l(0), field)),
        Statement::Return(passes::l(1)),
    ];
    passes::function("code", 1, &format!("closure* read{class}"), body)
}

// [ARC-11]
#[test]
fn a_closure_keeps_only_what_its_code_reads() {
    let unread = passes::simplified(vec![capturing(1), code(1, "")]);
    let text = text_of(&unread, "main");
    assert!(
        !text.contains("new") && text.contains("closure f1 {l0, "),
        "{text}"
    );
    let read = passes::simplified(vec![capturing(1), code(2, "*")]);
    assert!(text_of(&read, "main").contains("new 0 {l0}"), "{read}");
}

// [ARC-11]
#[test]
fn a_closure_that_goes_to_another_function_keeps_what_that_reads() {
    // The code of the closure gives the closure to a function, which reads the object in it.
    let entry = || {
        let body = vec![
            passes::define(1, Value::Number(3)),
            passes::define(2, passes::call(2, &[0, 1])),
            Statement::Return(passes::l(2)),
        ];
        passes::function("entry", 1, "closure* n result", body)
    };
    let inner = |field: u32| {
        let again = vec![
            passes::define(2, Value::Number(0)),
            passes::define(3, passes::call(2, &[0, 2])),
            Statement::Return(passes::l(3)),
        ];
        let end = vec![
            passes::define(4, Value::Field(passes::l(0), field)),
            passes::define(5, Value::Tag(passes::l(4))),
            Statement::Return(passes::l(5)),
        ];
        passes::function(
            "inner",
            2,
            "closure* n zero again read* tag",
            vec![passes::when(1, again, end)],
        )
    };
    let read = passes::simplified(vec![capturing(1), entry(), inner(2)]);
    assert!(text_of(&read, "main").contains("new 0 {l0}"), "{read}");
    let mut other = inner(1);
    other.locals[4].class = Class::Number;
    other.body.0[0] = passes::when(
        1,
        vec![
            passes::define(2, Value::Number(0)),
            passes::define(3, passes::call(2, &[0, 2])),
            Statement::Return(passes::l(3)),
        ],
        vec![
            passes::define(4, Value::Field(passes::l(0), 1)),
            Statement::Return(passes::l(4)),
        ],
    );
    let unread = passes::simplified(vec![capturing(1), entry(), other]);
    let text = text_of(&unread, "main");
    assert!(!text.contains("new"), "{text}");
}

// [ARC-11]
#[test]
fn a_closure_that_code_uses_as_a_value_keeps_everything() {
    let body = vec![
        passes::define(1, Value::Array(vec![passes::l(0)])),
        Statement::Return(passes::l(1)),
    ];
    let whole = passes::function("code", 1, "closure* kept*", body);
    let read = passes::simplified(vec![capturing(1), whole]);
    assert!(text_of(&read, "main").contains("new 0 {l0}"), "{read}");
}

// [ARC-11], [MODE-20]
#[test]
fn a_cell_stays_where_it_goes() {
    let mut main = capturing(1);
    main.locals[1].holds = Holds::Cell;
    let program = passes::simplified(vec![main, code(1, "")]);
    assert!(
        text_of(&program, "main").contains("new 0 {l0}"),
        "{program}"
    );
}

// [ARC-11], [TYP-31]
#[test]
fn the_word_about_types_stays_if_a_value_of_such_a_type_is_let_go_of() {
    // `generic(types, n)` calls a function that gives back a value of the type, and does not read it.
    let generic = || {
        let again = vec![
            passes::define(2, Value::Number(0)),
            passes::define(3, passes::call(1, &[0, 2])),
            Statement::Return(passes::l(3)),
        ];
        let runs = Value::Runtime(RuntimeFunction::FiberNew, Vec::new());
        let end = vec![passes::define(4, runs), Statement::Return(passes::l(1))];
        let mut generic = passes::function(
            "generic",
            2,
            "types n zero again given",
            vec![passes::when(1, again, end)],
        );
        generic.locals[4].class = Class::Unknown {
            types: passes::l(0),
            bit: 0,
        };
        generic
    };
    let main = || {
        let body = vec![
            passes::define(1, Value::Types(vec![TypeBit::Object])),
            passes::define(
                2,
                Value::Call(
                    FunctionId(1),
                    vec![passes::l(1), passes::l(0)],
                    Taken::NOTHING,
                ),
            ),
            Statement::Return(passes::l(2)),
        ];
        passes::function("main", 1, "n types result", body)
    };
    let program = passes::simplified(vec![main(), generic()]);
    assert!(
        text_of(&program, "main").contains("types [object]"),
        "{program}"
    );
    let mut other = generic();
    other.locals[4].class = Class::Number;
    let program = passes::simplified(vec![main(), other]);
    assert!(
        !text_of(&program, "main").contains("types [object]"),
        "{program}"
    );
}

// [ARC-11]
#[test]
fn what_can_fail_happens_also_if_nobody_reads_it() {
    let body = vec![
        passes::define(1, passes::call(2, &[0])),
        passes::define(2, passes::call(1, &[0, 1])),
        Statement::Return(passes::l(2)),
    ];
    let main = passes::function("main", 1, "n made* result", body);
    let makes = {
        let again = vec![
            passes::define(1, Value::Number(0)),
            passes::define(2, passes::call(2, &[1])),
            Statement::Return(passes::l(2)),
        ];
        let end = vec![
            passes::define(3, passes::object(0, &[0])),
            Statement::Return(passes::l(3)),
        ];
        passes::function(
            "makes",
            1,
            "n zero again* made*",
            vec![passes::when(0, again, end)],
        )
    };
    let program = passes::simplified(vec![
        main,
        repeating(1, "passes", Value::Copy(passes::l(0))),
        makes,
    ]);
    let text = text_of(&program, "main");
    assert_eq!(text.matches("call f").count(), 2, "{text}");
}

// [ARC-11], [TYP-31]
#[test]
fn nothing_is_read_for_the_class_of_a_value_that_is_gone() {
    // `opens(both, n)` reads a word about types and a value of such a type, and passes the value on to `drops`.
    let again = vec![
        passes::define(2, Value::Number(0)),
        passes::define(3, passes::call(1, &[0, 2])),
        Statement::Return(passes::l(3)),
    ];
    let end = vec![
        passes::define(4, Value::Field(passes::l(0), 0)),
        passes::define(5, Value::Field(passes::l(0), 1)),
        passes::define(6, passes::call(2, &[1, 5])),
        Statement::Return(passes::l(6)),
    ];
    let body = vec![passes::when(1, again, end)];
    let mut opens = passes::function("opens", 2, "both* n zero again types value result", body);
    opens.locals[5].class = Class::Unknown {
        types: passes::l(4),
        bit: 0,
    };
    let body = vec![
        passes::define(1, Value::Types(vec![TypeBit::Object])),
        passes::define(2, passes::object(0, &[0])),
        passes::define(3, passes::object(0, &[1, 2])),
        passes::define(4, passes::call(1, &[3, 0])),
        Statement::Return(passes::l(4)),
    ];
    let main = passes::function("main", 1, "n types made* both* result", body);
    let drops = repeating(2, "drops", Value::Copy(passes::l(0)));
    let program = passes::simplified(vec![main, opens, drops]);
    assert!(!text_of(&program, "main").contains("new"), "{program}");
    assert!(!text_of(&program, "opens").contains("field"), "{program}");
}

// [ARC-11], [TYP-31]
#[test]
fn nothing_is_read_for_the_class_of_a_parameter_that_nobody_reads() {
    // `ignores` is the code of a closure, which captured the word about the type of `value`. Somebody else has such a
    // closure too, so the function keeps its parameters. It sets a value outside of functions, so its code stays there.
    let body = vec![
        passes::define(3, Value::Field(passes::l(0), 1)),
        Statement::SetGlobal(GlobalId(0), passes::l(2)),
        Statement::Return(passes::l(2)),
    ];
    let mut ignores = passes::function("ignores", 3, "closure* value n types", body);
    ignores.locals[1].class = Class::Unknown {
        types: passes::l(3),
        bit: 0,
    };
    let closure = || Value::Closure(FunctionId(1), vec![passes::l(1)]);
    let body = vec![
        passes::define(1, Value::Types(vec![TypeBit::Object])),
        passes::define(2, passes::object(0, &[0])),
        passes::define(3, closure()),
        passes::define(4, passes::call(1, &[3, 2, 0])),
        passes::define(5, closure()),
        Statement::Return(passes::l(5)),
    ];
    let locals = "n types made* closure* result other*";
    let main = passes::function("main", 1, locals, body);
    let program = passes::simplified(vec![main, ignores]);
    let main = text_of(&program, "main");
    assert!(
        !main.contains("new") && main.matches("closure f1").count() == 1,
        "{program}"
    );
    assert!(!text_of(&program, "ignores").contains("field"), "{program}");
}
