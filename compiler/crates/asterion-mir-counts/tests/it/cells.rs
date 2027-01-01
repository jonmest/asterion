//! Values in cells, the variables that closures and clauses share: any code that runs can change them, also while a
//! function still reads the value that it got (MODE-20).

use asterion_abi::RuntimeFunction;
use asterion_mir::{Function, FunctionId, PlaceStep, Program, Statement, Static, Value, ends};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

use crate::mir;

fn found(program: &Program) -> String {
    mir::lines(&asterion_mir_verify::verify(
        program,
        Stage::Counted,
        Cores::ONE,
    ))
}

fn object(fields: &[u32]) -> Value {
    Value::New {
        tag: 0,
        fields: fields.iter().copied().map(mir::l).collect(),
    }
}

fn set_field(cell: u32, value: u32) -> Statement {
    Statement::SetField {
        object: mir::l(cell),
        field: 0,
        value: mir::l(value),
    }
}

/// `reading(items, change)`: calls `change`, and still reads `items` after that.
fn reading() -> Function {
    let change = Value::CallClosure(mir::l(1), vec![]);
    mir::function(
        "reading",
        2,
        "items* change* called length",
        vec![
            mir::define(2, change),
            mir::define(3, Value::Length(mir::l(0))),
            mir::ret(3),
        ],
    )
}

/// The code of a closure that puts a new array into the cell that it has.
fn change() -> Function {
    mir::function(
        "change",
        1,
        "closure* cell^ items* done",
        vec![
            mir::define(1, Value::Field(mir::l(0), 1)),
            mir::define(2, Value::Array(vec![])),
            set_field(1, 2),
            mir::define(3, Value::Number(0)),
            mir::ret(3),
        ],
    )
}

/// `main`: gives what is in a cell to `reading`, with a closure that changes the cell, and reads the cell again.
fn lending() -> Function {
    mir::function(
        "main",
        0,
        "items* cell^ shared* change* called last* length",
        vec![
            mir::define(0, Value::Array(vec![])),
            mir::define(1, object(&[0])),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, Value::Closure(FunctionId(2), vec![mir::l(1)])),
            mir::define(4, mir::call(1, &[2, 3])),
            mir::define(5, Value::Field(mir::l(1), 0)),
            mir::define(6, Value::Length(mir::l(5))),
            mir::ret(6),
        ],
    )
}

// [ARC-14], [MODE-20]
#[test]
fn a_value_from_a_cell_keeps_a_reference_while_code_runs_that_can_change_the_cell() {
    let program = mir::program(vec![lending(), reading(), change()]);
    let main = mir::counted(program, 0);
    let places = ["l2 = field l1.0", "dup l2", "l4 = call f1", "drop l2"];
    let places = places.map(|text| main.find(text).unwrap_or_else(|| panic!("{text}: {main}")));
    assert!(places.is_sorted(), "{main}");
}

// [ARC-19], [MODE-20]
#[test]
fn a_value_from_a_cell_without_a_reference_is_refused_where_code_runs() {
    let mut program = asterion_mir_counts::add_counts(
        mir::program(vec![lending(), reading(), change()]),
        Cores::ONE,
    );
    assert_eq!(found(&program), "");
    let main = program.functions.first_mut().unwrap();
    let l2 = mir::l(2);
    main.body.0.retain(
        |statement| !matches!(statement, Statement::Dup(local) | Statement::Drop(local) if *local == l2),
    );
    let found = found(&program);
    assert!(
        found.contains("local l2 `shared`")
            && found.contains("can change the cell l1 that it was read from"),
        "{found}"
    );
}

// [ARC-14], [MODE-20]
#[test]
fn an_element_needs_no_reference_if_the_array_from_the_cell_has_one() {
    let main = mir::function(
        "main",
        0,
        "items* cell^ shared* change* place element* length",
        vec![
            mir::define(0, Value::Array(vec![])),
            mir::define(1, object(&[0])),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, Value::Closure(FunctionId(2), vec![mir::l(1)])),
            mir::define(4, Value::Number(0)),
            mir::define(5, Value::Element(mir::l(2), mir::l(4))),
            mir::define(6, mir::call(1, &[5, 3])),
            mir::ret(6),
        ],
    );
    let main = mir::counted(mir::program(vec![main, reading(), change()]), 0);
    assert!(
        main.contains("dup l2") && !main.contains("dup l5"),
        "{main}"
    );
}

// [ARC-19], [MODE-20]
#[test]
fn a_change_through_one_local_reaches_what_was_read_through_another_one_with_the_same_cell() {
    let main = mir::function(
        "main",
        0,
        "items* cell^ same^ shared* new* length",
        vec![
            mir::define(0, Value::Array(vec![])),
            mir::define(1, object(&[0])),
            mir::define(2, Value::Copy(mir::l(1))),
            mir::define(3, Value::Field(mir::l(1), 0)),
            mir::define(4, Value::Array(vec![])),
            set_field(2, 4),
            mir::define(5, Value::Length(mir::l(3))),
            mir::release(1),
            mir::ret(5),
        ],
    );
    let program = mir::program(vec![main.clone()]);
    assert_eq!(
        found(&program),
        "in f0 `main`, local l3 `shared`, statement 6: it is used after the base l1 it was read from changed at statement 5, which may have freed it"
    );
    // The pass gives the value a reference.
    let mut uncounted = main;
    let drop = |statement: &Statement| matches!(statement, Statement::Drop(_));
    uncounted.body.0.retain(|statement| !drop(statement));
    let counted = mir::counted(mir::program(vec![uncounted]), 0);
    assert!(counted.contains("dup l3"), "{counted}");
}

// [ARC-19], [MODE-20]
#[test]
fn a_cell_goes_only_to_locals_that_are_marked() {
    let unmarked = |names: &str, body: Vec<Statement>, others: Vec<Function>| {
        let mut functions = vec![mir::function("main", 0, names, body)];
        functions.extend(others);
        let program = asterion_mir_counts::add_counts(mir::program(functions), Cores::ONE);
        found(&program).contains("a cell and a place that is not marked as one meet here")
    };
    let made = || {
        vec![
            mir::define(0, Value::Array(vec![])),
            mir::define(1, object(&[0])),
        ]
    };
    let mut copied = made();
    copied.extend([mir::define(2, Value::Copy(mir::l(1))), mir::ret(2)]);
    assert!(unmarked("items* cell^ copy*", copied, vec![]));
    let mut lent = made();
    lent.extend([mir::define(2, mir::call(1, &[1, 1])), mir::ret(2)]);
    assert!(unmarked("items* cell^ length", lent, vec![reading()]));
    // The closure is made with something else than the cell that its code expects.
    let mut captured = made();
    captured.extend([
        mir::define(2, Value::Closure(FunctionId(1), vec![mir::l(0)])),
        mir::ret(2),
    ]);
    assert!(unmarked("items* cell^ closure*", captured, vec![change()]));
}

// [ARC-19]
#[test]
fn a_local_without_counts_that_stands_for_an_object_needs_what_it_was_read_from() {
    let using = |value: Value| {
        let main = mir::function(
            "main",
            0,
            "handlers* closure* lent used",
            vec![
                mir::define(0, object(&[])),
                mir::define(1, object(&[0])),
                mir::define(2, value),
                mir::release(1),
                mir::define(3, mir::call(1, &[2])),
                mir::ret(3),
            ],
        );
        let called = mir::function("called", 1, "handlers", vec![mir::ret(0)]);
        found(&mir::program(vec![main, called]))
    };
    let wrong = "in f0 `main`, local l2 `lent`, statement 4: it is used after the base l1 it was read from changed at statement 3, which may have freed it";
    assert_eq!(using(Value::Field(mir::l(1), 0)), wrong);
    assert_eq!(using(Value::Copy(mir::l(1))), wrong);
    // A number is a copy, whatever happens to the object after that.
    assert_eq!(using(Value::Length(mir::l(1))), "");
}

// [ARC-19]
#[test]
fn a_local_without_counts_that_stands_for_an_object_goes_into_no_other_object() {
    let main = mir::function(
        "main",
        0,
        "handlers* closure* lent new* length",
        vec![
            mir::define(0, object(&[])),
            mir::define(1, object(&[0])),
            mir::define(2, Value::Field(mir::l(1), 0)),
            mir::define(3, object(&[2])),
            mir::define(4, Value::Length(mir::l(3))),
            mir::release(3),
            mir::release(1),
            mir::ret(4),
        ],
    );
    assert_eq!(
        found(&mir::program(vec![main])),
        "in f0 `main`, local l2 `lent`, statement 3: it stands for an object without a reference of its own, and gives it to a local that needs one"
    );
}

/// Takes the array out of the first field of `l1`, adds an item to it, and goes on with these statements.
fn emptied(after: Vec<Statement>) -> String {
    emptied_with("hello", after)
}

/// The same in a program whose static text is this one. All of it is in the block `'9`.
fn emptied_with(text: &str, after: Vec<Statement>) -> String {
    let path = PlaceStep::path(&[PlaceStep::Field(0)]).unwrap_or(0);
    let place = vec![mir::l(1), mir::l(3), mir::l(4)];
    let pushed = vec![mir::l(2), mir::l(4), mir::l(4)];
    let mut body = vec![
        mir::define(0, Value::Array(vec![])),
        mir::define(4, Value::Number(0)),
        mir::define(1, object(&[0, 4])),
        mir::define(2, Value::Field(mir::l(1), 0)),
        mir::dup(2),
        mir::define(3, Value::Number(path)),
        mir::define(5, Value::Runtime(RuntimeFunction::EmptyPlace, place)),
        mir::define(6, Value::Runtime(RuntimeFunction::ArrayPushOwned, pushed)),
    ];
    body.extend(after);
    body.push(mir::release(6));
    let names =
        "items* record* taken* path zero done more* read other* text* cell^ new* result shown*";
    let body = vec![mir::labeled(9, body), mir::ret(4)];
    let main = mir::function("main", 0, names, body);
    let called = mir::function("called", 1, "n", vec![mir::ret(0)]);
    let mut program = mir::program(vec![main, called]);
    program.statics = vec![Static::Text(text.to_owned())];
    found(&program)
}

/// A `match` with one arm, and the panic that stands behind the last one. Then nobody needs the record.
fn matched(arm: Vec<Statement>) -> Vec<Statement> {
    let mut first = vec![mir::when(4, vec![], vec![mir::leave(2)])];
    first.extend(arm);
    first.extend([mir::set(12, 4), mir::leave(1)]);
    let all = vec![
        mir::labeled(2, first),
        mir::define(13, mir::static_text()),
        mir::release(6),
        mir::release(1),
        Statement::Panic(mir::l(13), None),
    ];
    vec![mir::declare(12), mir::labeled(1, all), mir::release(1)]
}

/// Another field gets its value from a `match` after the change, as in
/// `{ items: s.items.push(1), text: match maybe { Some(_) => s.text, None => "" } }`.
// [ARC-19], [EXP-07]
#[test]
fn a_branch_can_read_what_is_beside_an_empty_place() {
    let shown = ends::NO_ARM_FITS;
    let beside = mir::define(7, Value::Field(mir::l(1), 1));
    assert_eq!(emptied_with(shown, matched(vec![beside.clone()])), "");
    let in_a_branch = mir::when(4, vec![beside.clone()], vec![]);
    assert_eq!(emptied_with(shown, matched(vec![in_a_branch])), "");
    let seen =
        "an array is taken out of it, and other code can run or read it before it has one again";
    let place = mir::define(8, Value::Field(mir::l(1), 0));
    let called = mir::define(7, mir::call(1, &[4]));
    // A block that began before the place was emptied.
    let left = mir::when(4, vec![mir::leave(9)], vec![]);
    for wrong in [place, called, left, mir::ret(4)] {
        let found = emptied_with(shown, matched(vec![wrong]));
        assert!(found.contains(seen), "{found}");
    }
    // A program can come to every other panic.
    let found = emptied_with("what the program says", matched(vec![beside]));
    assert!(found.contains(seen), "{found}");
}

// [ARC-19], [EXP-07]
#[test]
fn a_place_without_its_array_is_filled_before_anybody_can_see_it() {
    // The other field can be read. Then nobody needs the old record.
    let read = mir::define(7, Value::Field(mir::l(1), 1));
    assert_eq!(emptied(vec![read, mir::release(1)]), "");
    // So can text be made of a number, which nothing can stop.
    let text = Value::Runtime(RuntimeFunction::IntegerText, vec![mir::l(4), mir::l(4)]);
    let made = vec![mir::define(9, text), mir::release(1), mir::release(9)];
    assert_eq!(emptied(made), "");
    let seen =
        "an array is taken out of it, and other code can run or read it before it has one again";
    // Another variable can get a value, but not the record with the empty place.
    let given = |value: Vec<Statement>| {
        let text = Value::Runtime(RuntimeFunction::IntegerText, vec![mir::l(4), mir::l(4)]);
        let mut after = vec![mir::define(9, text), mir::define(10, object(&[9]))];
        after.extend(value);
        after.extend([set_field(10, 11), mir::release(1), mir::release(10)]);
        emptied(after)
    };
    let other = given(vec![mir::define(11, Value::Array(vec![]))]);
    assert_eq!(other, "");
    let record = given(vec![mir::define(11, Value::Copy(mir::l(1))), mir::dup(11)]);
    assert!(record.contains(seen), "{record}");
    let called = mir::define(7, mir::call(1, &[4]));
    let read = mir::define(8, Value::Field(mir::l(1), 0));
    for before in [called, read] {
        let found = emptied(vec![before, mir::release(1)]);
        assert!(found.contains(seen), "{found}");
    }
}

// [ARC-19], [EXP-07]
#[test]
fn a_record_that_is_made_only_to_take_an_array_out_of_it_is_never_filled() {
    let path = PlaceStep::path(&[PlaceStep::Field(0)]).unwrap_or(0);
    let found = |last: Statement| {
        let place = vec![mir::l(2), mir::l(3), mir::l(1)];
        let body = vec![
            mir::define(0, Value::Array(vec![])),
            mir::define(1, Value::Number(0)),
            mir::define(2, object(&[0, 1])),
            mir::define(3, Value::Number(path)),
            mir::define(4, Value::Runtime(RuntimeFunction::EmptyPlace, place)),
            last,
        ];
        let main = mir::function("main", 0, "items* zero record* path done", body);
        let found =
            asterion_mir_verify::verify(&mir::program(vec![main]), Stage::Lowered, Cores::ONE);
        mir::lines(&found)
    };
    assert_eq!(found(mir::ret(1)), "");
    assert!(found(mir::ret(2)).contains("an array is taken out of it"));
}

/// The local with the position in `replaced_at`, and one that is a copy of it, as a variable is in a program for a debugger.
const POSITION: u32 = 7;
const NAMED: u32 = 9;

/// Takes the array out of the element at position 0 of the array `l1`, and puts another element at a position, which is in one
/// of these locals.
fn replaced_at(position: u64, local: u32) -> String {
    let path = PlaceStep::path(&[PlaceStep::Element, PlaceStep::Field(0)]).unwrap_or(0);
    let place = vec![mir::l(1), mir::l(3), mir::l(4)];
    let replaced = vec![mir::l(1), mir::l(local), mir::l(6)];
    let body = vec![
        mir::define(0, Value::Array(vec![])),
        mir::define(4, Value::Number(0)),
        mir::define(2, object(&[0, 4])),
        mir::define(1, Value::Array(vec![mir::l(2)])),
        mir::define(3, Value::Number(path)),
        mir::define(5, Value::Runtime(RuntimeFunction::EmptyPlace, place)),
        mir::define(6, mir::static_text()),
        mir::define(POSITION, Value::Number(position)),
        mir::define(NAMED, Value::Copy(mir::l(POSITION))),
        mir::dup(1),
        mir::define(8, Value::Runtime(RuntimeFunction::ArrayWithOwned, replaced)),
        mir::release(6),
        mir::release(1),
        mir::release(8),
        mir::ret(4),
    ];
    let names = "items* records* record* path zero done other* position new* named";
    found(&mir::program(vec![mir::function("main", 0, names, body)]))
}

// [ARC-19], [EXP-07]
#[test]
fn an_empty_place_goes_with_its_element_only_if_that_is_the_one_replaced() {
    let seen = "an array is taken out of it";
    for local in [POSITION, NAMED] {
        assert_eq!(replaced_at(0, local), "");
        let other = replaced_at(1, local);
        assert!(other.contains(seen), "{other}");
    }
}
