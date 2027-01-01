//! What is left of small functions written by hand, after the simplifier. The check of MIR runs on each result.

use asterion_abi::{Kind, NumberType, PlaceStep, RuntimeFunction};
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Holds, LabelId, Local, LocalId, Operator,
    Program, Statement, Static, StaticId, Taken, Value,
};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

pub(crate) fn l(id: u32) -> LocalId {
    LocalId(id)
}

pub(crate) fn define(local: u32, value: Value) -> Statement {
    Statement::Let(l(local), value)
}

pub(crate) fn object(tag: u16, fields: &[u32]) -> Value {
    Value::New {
        tag,
        fields: fields.iter().map(|field| l(*field)).collect(),
    }
}

pub(crate) fn call(id: u32, arguments: &[u32]) -> Value {
    let arguments = arguments.iter().map(|local| l(*local)).collect();
    Value::Call(FunctionId(id), arguments, Taken::NOTHING)
}

pub(crate) fn when(condition: u32, then: Vec<Statement>, otherwise: Vec<Statement>) -> Statement {
    Statement::If {
        condition: l(condition),
        then: Block(then),
        otherwise: Block(otherwise),
    }
}

/// A function. A name of a local that ends with `*` holds objects, one that ends with `^` a cell, the others numbers.
pub(crate) fn function(
    name: &str,
    parameters: u32,
    locals: &str,
    body: Vec<Statement>,
) -> Function {
    let locals = locals.split_whitespace().map(|name| Local {
        name: name.trim_end_matches(['*', '^']).to_owned(),
        class: if name.ends_with(['*', '^']) {
            Class::Object
        } else {
            Class::Number
        },
        site: None,
        holds: if name.ends_with('^') {
            Holds::Cell
        } else {
            Holds::Value
        },
    });
    Function {
        name: name.to_owned(),
        convention: Convention::Code,
        parameters: (0..parameters).map(LocalId).collect(),
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: locals.collect(),
        body: Block(body),
    }
}

/// The program with these functions, of which the first one is `main`, after the simplifier.
pub(crate) fn simplified(functions: Vec<Function>) -> Program {
    simplified_with(functions, Vec::new())
}

/// The same, with these static objects before the one that the simplifier adds.
pub(crate) fn simplified_with(functions: Vec<Function>, mut statics: Vec<Static>) -> Program {
    statics.push(Static::Object {
        kind: Kind::Fields,
        tag: 1,
        fields: Vec::new(),
    });
    let program = Program {
        functions,
        statics,
        globals: 1,
        start: None,
        main: Some(FunctionId(0)),
        tests: Vec::new(),
        effects: Vec::new(),
        members: Vec::new(),
        sites: Vec::new(),
        names: None,
    };
    check(&program);
    let program = asterion_mir_simplify::simplify(program, Cores::ONE);
    check(&program);
    program
}

pub(crate) fn check(program: &Program) {
    let mistakes = asterion_mir_verify::verify(program, Stage::Lowered, Cores::ONE);
    let lines: Vec<String> = mistakes.iter().map(ToString::to_string).collect();
    assert!(lines.is_empty(), "{}\n{program}", lines.join("\n"));
}

pub(crate) fn main_of(program: &Program) -> String {
    program.functions.first().unwrap().to_string()
}

/// `half(n)`: an object of the variant 0 with the number, or the one of the variant 1 without fields.
fn half() -> Function {
    function(
        "half",
        1,
        "n some* none*",
        vec![
            when(
                0,
                vec![define(1, object(0, &[0])), Statement::Return(l(1))],
                vec![],
            ),
            define(2, Value::Static(StaticId(0))),
            Statement::Return(l(2)),
        ],
    )
}

// [ARC-11]
#[test]
fn a_variant_that_another_function_makes_and_this_one_opens_is_never_made() {
    let main = function(
        "main",
        1,
        "n given* variant zero is_some value other",
        vec![
            define(1, call(1, &[0])),
            define(2, Value::Tag(l(1))),
            define(3, Value::Number(0)),
            define(4, equal(2, 3)),
            when(
                4,
                vec![define(5, Value::Field(l(1), 0)), Statement::Return(l(5))],
                vec![],
            ),
            define(6, Value::Number(7)),
            Statement::Return(l(6)),
        ],
    );
    let program = simplified(vec![main, half()]);
    let text = main_of(&program);
    for gone in ["new", "static", "tag", "field", "call"] {
        assert!(!text.contains(gone), "{gone} in {text}");
    }
    assert_eq!(program.functions.len(), 1, "nobody calls `half` any more");
}

fn equal(left: u32, right: u32) -> Value {
    Value::Compare {
        operator: asterion_mir::Comparison::Equal,
        compared: asterion_mir::Compared::Word,
        left: l(left),
        right: l(right),
    }
}

// [ARC-11]
#[test]
fn an_object_that_leaves_the_function_is_made() {
    let main = function(
        "main",
        1,
        "n pair* read",
        vec![
            define(1, object(0, &[0, 0])),
            define(2, Value::Field(l(1), 1)),
            Statement::SetGlobal(asterion_mir::GlobalId(0), l(1)),
            Statement::Return(l(2)),
        ],
    );
    let text = main_of(&simplified(vec![main]));
    assert_eq!(text.matches("new").count(), 1, "{text}");
    assert!(!text.contains("field"), "{text}");
}

// [ARC-11]
#[test]
fn the_field_of_a_cell_is_read_again_after_a_call() {
    let main = function(
        "main",
        1,
        "n cell^ code* before called after sum",
        vec![
            define(1, object(0, &[0])),
            define(2, Value::Closure(FunctionId(1), vec![l(1)])),
            Statement::SetGlobal(asterion_mir::GlobalId(0), l(2)),
            define(3, Value::Field(l(1), 0)),
            define(4, Value::CallClosure(l(0), vec![])),
            define(5, Value::Field(l(1), 0)),
            define(6, add(3, 5)),
            Statement::Return(l(6)),
        ],
    );
    let code = function("code", 2, "itself* handlers", vec![Statement::Return(l(1))]);
    let text = main_of(&simplified(vec![main, code]));
    assert_eq!(text.matches("field").count(), 2, "{text}");
}

fn add(left: u32, right: u32) -> Value {
    Value::Wrapping {
        operator: Operator::Add,
        number: NumberType::I64,
        left: l(left),
        right: l(right),
    }
}

// [MODE-20]
#[test]
fn two_equal_calls_of_a_function_value_stay_two_also_if_nobody_reads_one() {
    let main = function(
        "main",
        1,
        "step* one first second third",
        vec![
            define(1, Value::Number(1)),
            define(2, Value::CallClosure(l(0), vec![l(1)])),
            define(3, Value::CallClosure(l(0), vec![l(1)])),
            define(4, Value::CallClosure(l(0), vec![l(1)])),
            Statement::Return(l(4)),
        ],
    );
    let text = main_of(&simplified(vec![main]));
    assert_eq!(text.matches("call closure").count(), 3, "{text}");
}

// [ARC-11]
#[test]
fn a_function_that_calls_itself_is_not_copied_without_end() {
    let round = function(
        "round",
        1,
        "n result",
        vec![define(1, call(1, &[0])), Statement::Return(l(1))],
    );
    let main = Function {
        name: "main".to_owned(),
        ..round.clone()
    };
    let text = main_of(&simplified(vec![main, round]));
    assert_eq!(text.matches("call").count(), 1, "{text}");
}

/// A function that keeps the key of an effect in a closure, and one that calls it with the key in a local without counts,
/// as each caller has it.
fn keeps_a_key(key: Option<Value>) -> String {
    let main = function(
        "main",
        1,
        "given key kept*",
        vec![
            define(1, key.unwrap_or(Value::Copy(l(0)))),
            define(2, call(1, &[1])),
            Statement::Return(l(2)),
        ],
    );
    let keeps = function(
        "keeps",
        1,
        "key* closure*",
        vec![
            define(1, Value::Closure(FunctionId(2), vec![l(0)])),
            Statement::Return(l(1)),
        ],
    );
    let kept = function("kept", 1, "closure*", vec![Statement::Return(l(0))]);
    main_of(&simplified(vec![main, keeps, kept]))
}

// [ARC-11], [EFF-38]
#[test]
fn a_function_that_keeps_the_key_of_an_effect_comes_to_its_call() {
    let text = keeps_a_key(Some(Value::Static(StaticId(0))));
    assert!(!text.contains("call"), "{text}");
    assert!(
        text.contains("static s0") && text.contains("closure f"),
        "{text}"
    );
}

// [ARC-11]
#[test]
fn a_function_that_counts_what_the_caller_does_not_stays_where_it_is() {
    // Nobody knows whether this one is a part of the program, so a second count could be missing.
    let text = keeps_a_key(None);
    assert!(text.contains("call f1"), "{text}");
}

// [EXP-07]
#[test]
fn the_fields_of_an_object_are_read_before_one_of_them_is_taken_over() {
    let push = Value::Runtime(RuntimeFunction::ArrayPushOwned, vec![l(1), l(2), l(2)]);
    let main = function(
        "main",
        1,
        "bag* items* kind longer* count made*",
        vec![
            define(1, Value::Field(l(0), 0)),
            define(2, Value::Number(0)),
            define(3, push),
            define(4, Value::Field(l(0), 1)),
            define(5, object(0, &[3, 4])),
            Statement::Return(l(5)),
        ],
    );
    let text = main_of(&simplified(vec![main]));
    let [last_read, taken] = [text.rfind("field"), text.find("ast_array_push_owned")];
    assert!(last_read.is_some() && last_read < taken, "{text}");
}

/// `ast_empty_place(object, the field 0 of the element, position)`
fn empty_field_of_element(object: u32, path: u32, position: u32) -> [Value; 2] {
    let way = [PlaceStep::Element, PlaceStep::Field(0)];
    let arguments = vec![l(object), l(path), l(position)];
    [
        Value::Number(PlaceStep::path(&way).unwrap_or(0)),
        Value::Runtime(RuntimeFunction::EmptyPlace, arguments),
    ]
}

/// `rows[at] = { items: rows[at].items.push(at), count: … }`, where the count is the local 8, which has the length of the
/// new array, or 10, which has the old count.
fn step_on_an_element(count: u32) -> String {
    let [path, empty] = empty_field_of_element(2, 5, 1);
    let mut body = vec![
        Statement::Declare(l(2)),
        Statement::Set(l(2), l(0)),
        define(3, Value::Element(l(2), l(1))),
        define(4, Value::Field(l(3), 0)),
        define(5, path),
        define(6, empty),
        define(
            7,
            Value::Runtime(RuntimeFunction::ArrayPushOwned, vec![l(4), l(1), l(1)]),
        ),
    ];
    body.extend([
        define(8, Value::Length(l(7))),
        define(9, Value::Element(l(2), l(1))),
        define(10, Value::Field(l(9), 1)),
        define(11, object(0, &[7, count])),
        define(
            12,
            Value::Runtime(RuntimeFunction::ArrayWithOwned, vec![l(2), l(1), l(11)]),
        ),
        Statement::Set(l(2), l(12)),
        Statement::Return(l(2)),
    ]);
    let locals = "given* at rows* row* items* path emptied longer* many again* count made* with*";
    main_of(&simplified(vec![function("main", 2, locals, body)]))
}

// [EXP-07]
#[test]
fn what_a_step_reads_after_it_emptied_a_place_comes_first() {
    let text = step_on_an_element(10);
    let [last_read, emptied] = [text.rfind("field"), text.find("ast_empty_place")];
    assert!(last_read.is_some() && last_read < emptied, "{text}");
}

// [EXP-07]
#[test]
fn what_a_step_reads_of_its_new_array_stays_after_the_change() {
    let text = step_on_an_element(8);
    let [length, changed] = [text.find("length"), text.find("ast_array_push_owned")];
    assert!(changed.is_some() && changed < length, "{text}");
}

// [ARC-11]
#[test]
fn a_record_that_changes_in_a_loop_becomes_variables() {
    let main = function(
        "main",
        1,
        "n first* point* x more next* read",
        vec![
            define(1, object(0, &[0, 0])),
            Statement::Declare(l(2)),
            Statement::Set(l(2), l(1)),
            Statement::Loop(
                LabelId(0),
                Block(vec![
                    define(3, Value::Field(l(2), 0)),
                    when(3, vec![Statement::Break(LabelId(0))], vec![]),
                    define(4, add(3, 0)),
                    define(5, object(0, &[4, 0])),
                    Statement::Set(l(2), l(5)),
                ]),
            ),
            define(6, Value::Field(l(2), 0)),
            Statement::Return(l(6)),
        ],
    );
    let text = main_of(&simplified(vec![main]));
    assert!(!text.contains("new") && !text.contains("field"), "{text}");
}

// [ARC-11]
#[test]
fn an_object_that_goes_into_another_one_is_made_after_the_loop_that_changes_it() {
    let changes = Statement::Loop(
        LabelId(0),
        Block(vec![
            define(3, Value::Field(l(2), 0)),
            when(3, vec![Statement::Break(LabelId(0))], vec![]),
            define(4, add(3, 0)),
            define(5, object(0, &[4])),
            Statement::Set(l(2), l(5)),
        ]),
    );
    let main = function(
        "main",
        1,
        "n first* inner* x more next* outer* read*",
        vec![
            define(1, object(0, &[0])),
            Statement::Declare(l(2)),
            Statement::Set(l(2), l(1)),
            changes,
            define(6, object(0, &[0, 2])),
            define(7, Value::Field(l(6), 1)),
            Statement::Return(l(7)),
        ],
    );
    let text = main_of(&simplified(vec![main]));
    let [last_change, made] = ["wrapping add", "new"].map(|what| text.find(what));
    assert!(last_change.is_some() && last_change < made, "{text}");
    assert_eq!(text.matches("new").count(), 1, "{text}");
}

// [EXP-07]
#[test]
fn a_push_tries_the_common_case_and_keeps_the_call() {
    let push = Value::Runtime(RuntimeFunction::ArrayPushOwned, vec![l(0), l(1), l(2)]);
    let main = function(
        "main",
        3,
        "items* item kind changed*",
        vec![define(3, push), Statement::Return(l(3))],
    );
    let program = asterion_mir_simplify::in_place(simplified(vec![main]));
    check(&program);
    let text = main_of(&program);
    assert!(
        text.contains("try push l4 l3 <- l0 = l1 objects l2"),
        "{text}"
    );
    assert_eq!(text.matches("ast_array_push_owned").count(), 1, "{text}");
    assert!(text.contains("ast_array_push_owned(l3, l1, l2)"), "{text}");
    assert!(!text.contains("declare"), "{text}");
}

// [EXP-07]
#[test]
fn a_set_tries_the_common_case_and_keeps_the_call() {
    let set = Value::Runtime(RuntimeFunction::ArrayWithOwned, vec![l(0), l(2), l(1)]);
    let main = function(
        "main",
        3,
        "items* value at changed*",
        vec![define(3, set), Statement::Return(l(3))],
    );
    let program = asterion_mir_simplify::in_place(simplified(vec![main]));
    check(&program);
    let text = main_of(&program);
    assert!(text.contains("try set l4 l3 = l0[l2] = l1"), "{text}");
    assert_eq!(text.matches("ast_array_with_owned").count(), 1, "{text}");
    assert!(text.contains("ast_array_with_owned(l3, l2, l1)"), "{text}");
}

// [EXP-07]
#[test]
fn a_wide_push_and_set_keep_their_two_words() {
    let push = Value::Runtime(RuntimeFunction::ArrayPushOwnedWide, vec![l(2), l(0), l(1)]);
    let set = Value::Runtime(
        RuntimeFunction::ArrayWithOwnedWide,
        vec![l(2), l(3), l(0), l(1)],
    );
    let wide = function(
        "wide",
        4,
        "first second items* at changed* result*",
        vec![define(4, push), define(5, set), Statement::Return(l(5))],
    );
    let program = asterion_mir_simplify::in_place(simplified(vec![wide]));
    check(&program);
    let text = main_of(&program);
    assert!(text.contains("try push l6 l4 <- l2 = l0 l1"), "{text}");
    assert!(text.contains("try set l8 l5 = l2[l3] = l0 l1"), "{text}");
    assert_eq!(
        text.matches("ast_array_push_owned_wide").count(),
        1,
        "{text}"
    );
    assert_eq!(
        text.matches("ast_array_with_owned_wide").count(),
        1,
        "{text}"
    );
}
