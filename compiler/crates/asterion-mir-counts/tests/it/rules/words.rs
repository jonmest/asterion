//! The further words that a function gives back besides the one of `Return`.

use asterion_abi::{Kind, RESULT_WORDS};
use asterion_mir::{
    Class, Function, FunctionId, Program, Statement, Static, StaticField, StaticId, TypeBit, Value,
};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

const COUNT: &str = "the further words are not those that the function says";
const CLASS: &str = "it is a further word, and is an object for only one of";
const UNSEEN: &str = "is called by somebody who cannot know that";
const MANY: &str = "gives more words than each machine has registers for";

fn further(call: u32, position: u32) -> Value {
    Value::Further(mir::l(call), position)
}

/// Gives back a number, a text, and another number.
fn parts() -> Function {
    let body = vec![
        mir::define(0, Value::Number(1)),
        mir::define(1, Value::Static(StaticId(0))),
        mir::define(2, mir::join(1, 1)),
        Statement::Further(vec![mir::l(2), mir::l(0)]),
        mir::ret(0),
    ];
    let mut function = mir::function("parts", 0, "one text* both*", body);
    function.further = vec![Class::Object, Class::Number];
    function
}

/// Calls `parts`, and gives back the last number.
fn main() -> Function {
    let body = vec![
        mir::define(0, mir::call(1, &[])),
        mir::define(1, further(0, 0)),
        mir::define(2, further(0, 1)),
        mir::ret(2),
    ];
    mir::function("main", 0, "first text* last", body)
}

fn found(program: &Program, stage: Stage) -> String {
    mir::lines(&asterion_mir_verify::verify(program, stage, Cores::ONE))
}

fn refused(program: &Program, what: &str) {
    let found = found(program, Stage::Lowered);
    assert!(
        found.contains(what),
        "expected `{what}`:\n{found}\n{program}"
    );
}

/// The program after a change of `main` and `parts`.
fn changed(change: impl FnOnce(&mut Function, &mut Function)) -> Program {
    let (mut main, mut parts) = (main(), parts());
    change(&mut main, &mut parts);
    mir::program(vec![main, parts])
}

// [ARC-19]
#[test]
fn words_that_are_all_taken_are_right_also_with_their_counts() {
    let program = mir::program(vec![main(), parts()]);
    assert_eq!(found(&program, Stage::Lowered), "", "{program}");
    let counted = asterion_mir_counts::add_counts(program, Cores::ONE);
    assert_eq!(found(&counted, Stage::Counted), "", "{counted}");
    // The caller lets go of the text, which it has alone, and the function does not.
    let text = counted.to_string();
    let (main, parts) = text.split_once("parts(").unwrap();
    assert_eq!(
        (
            main.matches("drop").count(),
            parts.matches("drop l2").count()
        ),
        (1, 0),
        "{text}"
    );
}

/// `gives_on` returns the text, which is a further word of `parts`, and `main` takes it for the object that it is.
// [ARC-19]
#[test]
fn a_word_that_is_an_object_can_be_the_result_of_another_function() {
    let body = vec![
        mir::define(0, mir::call(2, &[])),
        mir::define(1, further(0, 0)),
        mir::define(2, further(0, 1)),
        mir::ret(1),
    ];
    let gives_on = mir::function("gives_on", 0, "first text* last", body);
    let body = vec![mir::define(0, mir::call(1, &[])), mir::ret(0)];
    let main = mir::function("main", 0, "text*", body);
    let program = mir::program(vec![main, gives_on, parts()]);
    assert_eq!(found(&program, Stage::Lowered), "", "{program}");
    let counted = asterion_mir_counts::add_counts(program, Cores::ONE);
    assert_eq!(found(&counted, Stage::Counted), "", "{counted}");
}

// [ARC-19]
#[test]
fn a_word_that_is_not_taken_or_taken_twice_is_refused() {
    let left_out = |at: usize| changed(|main, _| drop(main.body.0.remove(at)));
    refused(&left_out(1), COUNT);
    let last = changed(|main, _| {
        main.body.0.remove(2);
        main.body.0[2] = mir::ret(0);
    });
    refused(&last, COUNT);
    let twice = changed(|main, _| main.body.0[2] = mir::define(2, further(0, 0)));
    refused(&twice, COUNT);
    let late = changed(|main, _| main.body.0.insert(1, mir::define(3, Value::Number(1))));
    refused(&late, COUNT);
}

// [ARC-19]
#[test]
fn a_function_that_gives_other_words_than_it_says_is_refused() {
    refused(&changed(|_, parts| drop(parts.body.0.remove(3))), COUNT);
    let fewer = Statement::Further(vec![mir::l(2)]);
    refused(&changed(|_, parts| parts.body.0[3] = fewer), COUNT);
    let away = changed(|_, parts| parts.body.0.insert(4, mir::define(3, Value::Number(1))));
    refused(&away, COUNT);
    let turned = Statement::Further(vec![mir::l(0), mir::l(2)]);
    refused(&changed(|_, parts| parts.body.0[3] = turned), CLASS);
    refused(&changed(|_, parts| parts.further.swap(0, 1)), CLASS);
}

// [ARC-19]
#[test]
fn an_object_that_the_caller_takes_for_a_number_is_refused() {
    refused(
        &changed(|main, _| main.locals[1].class = Class::Number),
        CLASS,
    );
}

/// `parts` with a type parameter, whose word with types it gets.
fn generic(bits: Vec<TypeBit>, class: Class) -> Program {
    let gives = vec![
        mir::define(2, Value::Number(1)),
        Statement::Further(vec![mir::l(1)]),
        mir::ret(2),
    ];
    let mut parts = mir::function("same", 2, "types value one", gives);
    let unknown = Class::Unknown {
        types: mir::l(0),
        bit: 0,
    };
    parts.locals[1].class = unknown;
    parts.further = vec![unknown];
    let body = vec![
        mir::define(0, Value::Types(bits)),
        mir::define(1, Value::Static(StaticId(0))),
        mir::define(2, mir::call(1, &[0, 1])),
        mir::define(3, further(2, 0)),
        mir::ret(2),
    ];
    let mut main = mir::function("main", 0, "types text* one value", body);
    main.locals[3].class = class;
    mir::program(vec![main, parts])
}

// [ARC-19], [TYP-31]
#[test]
fn the_word_with_types_says_what_a_generic_word_is() {
    let right = generic(vec![TypeBit::Object], Class::Object);
    assert_eq!(found(&right, Stage::Lowered), "", "{right}");
    refused(&generic(vec![TypeBit::Object], Class::Number), CLASS);
}

// [ARC-19]
#[test]
fn a_function_that_somebody_calls_without_its_name_has_no_further_words() {
    let closure = Value::Closure(FunctionId(1), Vec::new());
    let captured = changed(|main, _| main.body.0.insert(0, mir::define(1, closure)));
    refused(&captured, UNSEEN);
    let mut fixed = changed(|_, _| {});
    fixed.statics.push(Static::Object {
        kind: Kind::Closure,
        tag: 0,
        fields: vec![StaticField::Code(FunctionId(1))],
    });
    refused(&fixed, UNSEEN);
    let mut started = changed(|_, _| {});
    started.start = Some(FunctionId(1));
    refused(&started, UNSEEN);
}

// [ARC-19], [ARC-18]
#[test]
fn a_function_gives_no_more_words_than_there_are_registers() {
    let of = |words: usize| {
        let one = mir::l(0);
        let gives = vec![
            mir::define(0, Value::Number(1)),
            Statement::Further(vec![one; words - 1]),
            mir::ret(0),
        ];
        let mut gives = mir::function("gives", 0, "one", gives);
        gives.further = vec![Class::Number; words - 1];
        mir::program(vec![
            mir::function(
                "main",
                0,
                "zero",
                vec![mir::define(0, Value::Number(0)), mir::ret(0)],
            ),
            gives,
        ])
    };
    assert_eq!(found(&of(RESULT_WORDS), Stage::Lowered), "");
    refused(&of(RESULT_WORDS + 1), MANY);
}
