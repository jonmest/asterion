//! Fields that a function gets in the place of an object. The functions here call themselves, so that their code does not
//! come to their calls.

use asterion_mir::{Class, Function, FunctionId, Holds, Program, Statement, Taken, TypeBit, Value};

use crate::passes;

fn text_of(program: &Program, name: &str) -> String {
    let mut functions = program.functions.iter();
    let found = functions.find(|function| function.name == name);
    found
        .unwrap_or_else(|| panic!("no {name} in {program}"))
        .to_string()
}

/// Makes an object of two numbers, and gives it to function 1.
fn main() -> Function {
    let body = vec![
        passes::define(1, passes::object(0, &[0, 0])),
        passes::define(2, passes::call(1, &[1, 0])),
        Statement::Return(passes::l(2)),
    ];
    passes::function("main", 1, "n made* result", body)
}

/// `opens(both, n)`: reads both fields first, and then makes such an object of them and calls itself, until `n` is zero.
fn opens() -> Function {
    let again = vec![
        passes::define(4, passes::object(0, &[3, 2])),
        passes::define(5, Value::Number(0)),
        passes::define(6, passes::call(1, &[4, 5])),
        Statement::Return(passes::l(6)),
    ];
    let body = vec![
        passes::define(2, Value::Field(passes::l(0), 0)),
        passes::define(3, Value::Field(passes::l(0), 1)),
        passes::when(1, again, vec![Statement::Return(passes::l(2))]),
    ];
    passes::function("opens", 2, "both* n first second next* zero again", body)
}

// [ARC-11]
#[test]
fn an_object_that_a_function_opens_first_is_never_made() {
    let program = passes::simplified(vec![main(), opens()]);
    let text = program.to_string();
    assert!(
        !text.contains("= new") && !text.contains("= field"),
        "{text}"
    );
    assert!(
        text_of(&program, "main").contains("call f1(l0, l0, l0)"),
        "{text}"
    );
}

fn is_made(opens: Function) -> bool {
    let program = passes::simplified(vec![main(), opens]);
    text_of(&program, "main").contains("= new")
}

// [ARC-11]
#[test]
fn an_object_that_a_function_uses_as_a_value_is_made() {
    assert!(!is_made(opens()));
    let mut keeps = opens();
    let last = keeps.body.0.len() - 1;
    let end = vec![
        passes::define(7, Value::Tag(passes::l(0))),
        Statement::Return(passes::l(7)),
    ];
    if let Statement::If { otherwise, .. } = &mut keeps.body.0[last] {
        otherwise.0 = end;
    }
    let mut tag = keeps.locals[1].clone();
    "tag".clone_into(&mut tag.name);
    keeps.locals.push(tag);
    assert!(is_made(keeps));
}

/// A variant may not have the field that only one way reads.
// [ARC-11]
#[test]
fn a_field_that_is_read_on_one_way_only_stays_there() {
    let end = vec![
        passes::define(2, Value::Field(passes::l(0), 0)),
        Statement::Return(passes::l(2)),
    ];
    let again = vec![
        passes::define(4, passes::object(0, &[1, 1])),
        passes::define(5, Value::Number(1)),
        passes::define(6, passes::call(1, &[4, 5])),
        Statement::Return(passes::l(6)),
    ];
    let body = vec![passes::when(1, end, again)];
    let reads = passes::function("reads", 2, "both* n first second next* one again", body);
    let program = passes::simplified(vec![main(), reads]);
    assert!(text_of(&program, "main").contains("= new"), "{program}");
    assert!(text_of(&program, "reads").contains("= field"), "{program}");
}

// [ARC-11], [MODE-20]
#[test]
fn a_cell_goes_on_as_a_whole() {
    let mut main = main();
    main.locals[1].holds = Holds::Cell;
    main.body.0[0] = passes::define(1, passes::object(0, &[0]));
    let mut opens = opens();
    opens.locals[0].holds = Holds::Cell;
    opens.locals[4].holds = Holds::Cell;
    opens.body.0.remove(1);
    opens.locals[3].name = "unused".to_owned();
    if let Statement::If { then, .. } = &mut opens.body.0[1] {
        then.0[0] = passes::define(4, passes::object(0, &[2]));
    }
    let program = passes::simplified(vec![main, opens]);
    assert!(text_of(&program, "main").contains("= new"), "{program}");
}

// [ARC-11]
#[test]
fn a_function_whose_address_somebody_has_keeps_its_parameters() {
    let mut main = main();
    main.body.0.insert(
        1,
        passes::define(3, Value::Closure(FunctionId(1), Vec::new())),
    );
    main.body.0.insert(
        2,
        Statement::SetGlobal(asterion_mir::GlobalId(0), passes::l(3)),
    );
    let mut closure = main.locals[1].clone();
    "closure".clone_into(&mut closure.name);
    main.locals.push(closure);
    // As the code of a closure, it gets the closure first, and that has captured nothing.
    let mut opens = opens();
    opens.body.0.splice(
        0..2,
        [
            passes::define(2, Value::Tag(passes::l(0))),
            passes::define(3, Value::Tag(passes::l(0))),
        ],
    );
    let program = passes::simplified(vec![main, opens]);
    assert_eq!(program.functions[1].parameters.len(), 2, "{program}");
}

// [ARC-11], [TYP-31]
#[test]
fn a_field_keeps_the_word_that_says_whether_it_is_an_object() {
    // `shows(both, n)`: a word about types, and a value of such a type that it gives back.
    let again = vec![
        passes::define(4, passes::object(0, &[2, 3])),
        passes::define(5, Value::Number(0)),
        passes::define(6, passes::call(1, &[4, 5])),
        Statement::Return(passes::l(6)),
    ];
    let body = vec![
        passes::define(2, Value::Field(passes::l(0), 0)),
        passes::define(3, Value::Field(passes::l(0), 1)),
        passes::when(1, again, vec![Statement::Return(passes::l(3))]),
    ];
    let mut shows = passes::function("shows", 2, "both* n types value next* zero again", body);
    let unknown = Class::Unknown {
        types: passes::l(2),
        bit: 0,
    };
    shows.locals[3].class = unknown;
    shows.locals[6].class = unknown;
    let body = vec![
        passes::define(1, Value::Types(vec![TypeBit::Object])),
        passes::define(2, passes::object(1, &[])),
        passes::define(3, passes::object(0, &[1, 2])),
        passes::define(
            4,
            Value::Call(
                FunctionId(1),
                vec![passes::l(3), passes::l(0)],
                Taken::NOTHING,
            ),
        ),
        Statement::Return(passes::l(4)),
    ];
    let main = passes::function("main", 1, "n types value* both* result*", body);
    let program = passes::simplified(vec![main, shows]);
    let shows = text_of(&program, "shows");
    assert!(shows.contains("value (object if l1 bit 0)"), "{shows}");
    assert!(!program.to_string().contains("= new 0"), "{program}");
}
