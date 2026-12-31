//! Functions that give back the parts of an object in its place. They call themselves, so that their code does not come
//! to their calls.

use asterion_mir::{
    Class, Function, FunctionId, GlobalId, Program, Statement, Static, StaticField, StaticId,
    Taken, TypeBit, Value,
};

use crate::passes;

fn text_of(program: &Program, name: &str) -> String {
    let mut functions = program.functions.iter();
    let found = functions.find(|function| function.name == name);
    found
        .unwrap_or_else(|| panic!("no {name} in {program}"))
        .to_string()
}

/// `makes(n, item)`: calls itself with zero, and in the end gives back what `end` leaves in local 5.
fn makes(end: Vec<Statement>, names: &str) -> Function {
    let again = vec![
        passes::define(2, Value::Number(0)),
        passes::define(3, passes::call(1, &[2, 1])),
        Statement::Return(passes::l(3)),
    ];
    let mut end = end;
    end.push(Statement::Return(passes::l(5)));
    let body = vec![passes::when(0, again, end)];
    passes::function(
        "makes",
        2,
        &format!("n item* zero again* other {names}"),
        body,
    )
}

/// Gives back an object with the two parameters.
fn pair() -> Function {
    makes(vec![passes::define(5, passes::object(0, &[0, 1]))], "made*")
}

/// Calls `makes`, and gives back what `rest` leaves in local 3.
fn main(rest: Vec<Statement>, names: &str) -> Function {
    let mut body = vec![passes::define(2, passes::call(1, &[0, 1]))];
    body.extend(rest);
    body.push(Statement::Return(passes::l(3)));
    passes::function("main", 2, &format!("n item* called* {names}"), body)
}

fn opens() -> Function {
    main(
        vec![passes::define(3, Value::Field(passes::l(2), 0))],
        "number",
    )
}

// [ARC-11]
#[test]
fn an_object_that_a_caller_only_opens_is_never_made() {
    let program = passes::simplified(vec![opens(), pair()]);
    let text = program.to_string();
    assert!(!text.contains("= new"), "{text}");
    // What another call of itself gave goes on as it is.
    let makes = text_of(&program, "makes");
    assert_eq!(makes.matches("further").count(), 3, "{makes}");
    assert_eq!(program.functions[1].further, [Class::Object], "{text}");
}

// [ARC-11]
#[test]
fn an_object_that_a_caller_keeps_is_made_there_once() {
    let keeps = vec![
        passes::define(4, Value::Field(passes::l(2), 0)),
        Statement::SetGlobal(GlobalId(0), passes::l(2)),
        passes::define(3, Value::Copy(passes::l(4))),
    ];
    let program = passes::simplified(vec![main(keeps, "number read"), pair()]);
    let text = text_of(&program, "main");
    assert_eq!(text.matches("= new 0").count(), 1, "{text}");
    assert!(!text_of(&program, "makes").contains("= new"), "{program}");
}

// [ARC-11]
#[test]
fn a_function_whose_result_nobody_opens_makes_it_itself() {
    let keeps = vec![
        Statement::SetGlobal(GlobalId(0), passes::l(2)),
        passes::define(3, Value::Number(1)),
    ];
    let program = passes::simplified(vec![main(keeps, "number"), pair()]);
    assert!(program.functions[1].further.is_empty(), "{program}");
    assert!(text_of(&program, "makes").contains("= new"), "{program}");
}

// [ARC-11]
#[test]
fn a_function_whose_address_somebody_has_makes_its_result() {
    let mut first = opens();
    first.body.0.insert(
        0,
        passes::define(4, Value::Closure(FunctionId(1), Vec::new())),
    );
    first
        .body
        .0
        .insert(1, Statement::SetGlobal(GlobalId(0), passes::l(4)));
    first.locals.push(first.locals[1].clone());
    let program = passes::simplified(vec![first, pair()]);
    assert!(program.functions[1].further.is_empty(), "{program}");
}

// [ARC-11]
#[test]
fn an_object_that_the_function_only_got_stays_one() {
    let gives = makes(vec![passes::define(5, Value::Copy(passes::l(1)))], "same*");
    let program = passes::simplified(vec![opens(), gives]);
    assert!(program.functions[1].further.is_empty(), "{program}");
    assert!(text_of(&program, "main").contains("= field"), "{program}");
}

/// Gives back variant 1 with a number and an object, or variant 0, which has no fields and is a part of the program.
fn maybe() -> Program {
    let some = vec![
        passes::define(6, Value::Number(7)),
        passes::define(7, passes::object(1, &[6, 1])),
        Statement::Set(passes::l(5), passes::l(7)),
    ];
    let none = vec![
        passes::define(8, Value::Static(StaticId(0))),
        Statement::Set(passes::l(5), passes::l(8)),
    ];
    let end = vec![
        Statement::Declare(passes::l(5)),
        passes::define(4, Value::Tag(passes::l(1))),
        passes::when(4, some, none),
    ];
    let makes = makes(end, "result* seven some* none*");
    let opens = vec![
        passes::define(4, Value::Tag(passes::l(2))),
        Statement::Declare(passes::l(3)),
        passes::when(
            4,
            vec![
                passes::define(5, Value::Field(passes::l(2), 0)),
                Statement::Set(passes::l(3), passes::l(5)),
            ],
            vec![
                passes::define(6, Value::Number(0)),
                Statement::Set(passes::l(3), passes::l(6)),
            ],
        ),
    ];
    let mut program = Program {
        functions: vec![main(opens, "number tag first zero"), makes],
        statics: vec![Static::Object {
            kind: asterion_abi::Kind::Fields,
            tag: 0,
            fields: Vec::new(),
        }],
        ..Program::default()
    };
    program.main = Some(FunctionId(0));
    program
}

// [ARC-11]
#[test]
fn the_first_word_is_the_variant_and_an_object_that_is_missing_is_the_empty_one() {
    let program = asterion_mir_simplify::simplify(maybe(), asterion_span::Cores::ONE);
    let text = program.to_string();
    assert!(!text.contains("= new"), "{text}");
    let further = [Class::Number, Class::Object];
    assert_eq!(program.functions[1].further, further, "{text}");
    assert!(text_of(&program, "makes").contains("= static s0"), "{text}");
    assert!(!text_of(&program, "main").contains("= tag"), "{text}");
}

// [ARC-11]
#[test]
fn an_object_inside_of_the_result_is_given_in_words_as_well() {
    let end = vec![
        passes::define(6, passes::object(0, &[0, 1])),
        passes::define(5, passes::object(0, &[6, 0])),
    ];
    let inside = vec![
        passes::define(4, Value::Field(passes::l(2), 0)),
        passes::define(3, Value::Field(passes::l(4), 0)),
    ];
    let functions = vec![main(inside, "number inner*"), makes(end, "outer* inner*")];
    let program = passes::simplified(functions);
    assert!(!program.to_string().contains("= new"), "{program}");
    assert_eq!(program.functions[1].further.len(), 2, "{program}");
}

// [ARC-11], [TYP-31]
#[test]
fn a_word_of_a_type_parameter_is_what_the_caller_says() {
    // `makes(types, item)`, whose second parameter is an object only if the first says so.
    let mut generic = pair();
    let unknown = Class::Unknown {
        types: passes::l(0),
        bit: 0,
    };
    generic.locals[1].class = unknown;
    let again = Value::Call(
        FunctionId(1),
        vec![passes::l(0), passes::l(1)],
        Taken::NOTHING,
    );
    if let Statement::If { then, .. } = &mut generic.body.0[0] {
        then.0[1] = passes::define(3, again);
    }
    let mut caller = opens();
    caller.body.0[0] = passes::define(2, passes::call(1, &[4, 1]));
    caller
        .body
        .0
        .insert(0, passes::define(4, Value::Types(vec![TypeBit::Object])));
    let mut types = caller.locals[0].clone();
    "types".clone_into(&mut types.name);
    caller.locals.push(types);
    caller.body.0[2] = passes::define(3, Value::Field(passes::l(2), 1));
    caller.locals[3].class = Class::Object;
    let program = passes::simplified(vec![caller, generic]);
    assert!(!program.to_string().contains("= new"), "{program}");
    assert_eq!(program.functions[1].further, [unknown], "{program}");
}

/// Function `at` of a chain of 24: calls itself, gives back variant 0, or gives on what the next one gives. Only the last
/// one gives back variant 1.
fn link(at: u32) -> Function {
    let last = if at == 24 {
        passes::object(1, &[0])
    } else {
        passes::call(at + 1, &[0, 1])
    };
    let again = vec![
        passes::define(2, Value::Number(0)),
        passes::define(3, passes::call(at, &[2, 1])),
        Statement::Return(passes::l(3)),
    ];
    let own = vec![
        passes::define(4, passes::object(0, &[1])),
        Statement::Return(passes::l(4)),
    ];
    let next = vec![passes::define(5, last), Statement::Return(passes::l(5))];
    let body = vec![passes::when(0, again, vec![passes::when(1, own, next)])];
    passes::function("link", 2, "n kind zero again* own* next*", body)
}

// [ARC-11]
#[test]
fn a_variant_that_comes_from_far_away_is_known_to_all_who_give_it_on() {
    let opens = vec![passes::define(3, Value::Tag(passes::l(2)))];
    let body = [
        vec![passes::define(2, passes::call(1, &[0, 1]))],
        opens,
        vec![Statement::Return(passes::l(3))],
    ];
    let main = passes::function("main", 2, "n kind called* tag", body.concat());
    let functions = [main].into_iter().chain((1..=24).map(link)).collect();
    let program = passes::simplified(functions);
    for function in &program.functions[1..] {
        let text = function.to_string();
        // The variant is a word of its own, or the function makes the object.
        let gives_variant = function.further.len() == 1;
        assert!(gives_variant || text.contains("= new"), "{program}");
    }
}

// [ARC-11]
#[test]
fn an_object_keeps_the_field_that_it_was_made_with() {
    // The number changes between the object and the return.
    let end = vec![
        Statement::Declare(passes::l(6)),
        Statement::Set(passes::l(6), passes::l(0)),
        passes::define(5, passes::object(0, &[6, 1])),
        passes::define(7, Value::Number(77)),
        Statement::Set(passes::l(6), passes::l(7)),
        Statement::SetGlobal(GlobalId(0), passes::l(6)),
    ];
    let functions = vec![opens(), makes(end, "made* changing later")];
    let program = passes::simplified(functions);
    let makes = text_of(&program, "makes");
    assert_eq!(program.functions[1].further.len(), 1, "{makes}");
    let last = makes.rsplit("return ").next().unwrap();
    let last = last.lines().next().unwrap();
    assert!(!makes.contains(&format!("{last} = number 77")), "{makes}");
    assert!(!makes.contains(&format!("set {last} = ")), "{makes}");
}

// [ARC-11]
#[test]
fn an_object_of_the_program_gives_its_own_numbers() {
    let end = vec![passes::define(5, Value::Static(StaticId(0)))];
    let mut program = Program {
        functions: vec![opens(), makes(end, "fixed*")],
        statics: vec![Static::Object {
            kind: asterion_abi::Kind::Fields,
            tag: 0,
            fields: vec![StaticField::Number(41), StaticField::Number(43)],
        }],
        ..Program::default()
    };
    program.main = Some(FunctionId(0));
    let program = asterion_mir_simplify::simplify(program, asterion_span::Cores::ONE);
    let makes = text_of(&program, "makes");
    assert!(makes.contains("= number 41"), "{program}");
    assert!(!makes.contains("= static s0"), "{program}");
}
