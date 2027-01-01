//! Which arrays get their room before the loop that fills them (decision 0124).

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_mir::{
    Block, Compared, Comparison, Function, LabelId, Operator, Program, Statement, Value,
};

use crate::passes;

/// The locals of [`filled`].
const LOCALS: &str = "items* empty* array* end zero at inside item one next types longer* other*";

pub(crate) fn less(left: u32, right: u32) -> Value {
    Value::Compare {
        operator: Comparison::Less,
        compared: Compared::Number(NumberType::Usize),
        left: passes::l(left),
        right: passes::l(right),
    }
}

pub(crate) fn next(at: u32, one: u32) -> Value {
    Value::Wrapping {
        operator: Operator::Add,
        number: NumberType::Usize,
        left: passes::l(at),
        right: passes::l(one),
    }
}

pub(crate) fn push(array: u32, item: u32, types: u32) -> Value {
    Value::Runtime(
        RuntimeFunction::ArrayPushOwned,
        vec![passes::l(array), passes::l(item), passes::l(types)],
    )
}

fn main_of(program: &Program) -> String {
    program.functions.first().unwrap().to_string()
}

/// `for item in items { .. }`, which fills an array with `adds`. The local 7 is the item.
fn filled(adds: Vec<Statement>) -> Function {
    let item = passes::define(7, Value::Element(passes::l(0), passes::l(5)));
    counting(vec![], item, next(5, 8), adds)
}

/// A loop that fills an array, with what comes `before` it, how each round begins, and the number of the next round.
fn counting(
    before: Vec<Statement>,
    begins: Statement,
    goes_on: Value,
    adds: Vec<Statement>,
) -> Function {
    let label = LabelId(0);
    let mut round = vec![
        passes::define(6, less(5, 3)),
        passes::when(6, vec![], vec![Statement::Break(label)]),
        begins,
        passes::define(8, Value::Number(1)),
        passes::define(9, goes_on),
        Statement::Set(passes::l(5), passes::l(9)),
        passes::define(10, Value::Number(0)),
    ];
    round.extend(adds);
    let mut statements = vec![
        passes::define(1, Value::Array(vec![])),
        passes::define(2, Value::Copy(passes::l(1))),
        passes::define(3, Value::Length(passes::l(0))),
        passes::define(4, Value::Number(0)),
        passes::define(5, Value::Copy(passes::l(4))),
    ];
    statements.extend(before);
    statements.extend([
        Statement::Loop(label, Block(round)),
        Statement::Return(passes::l(2)),
    ]);
    passes::function("main", 1, LOCALS, statements)
}

fn adds_one() -> Vec<Statement> {
    vec![
        passes::define(11, push(2, 7, 10)),
        Statement::Set(passes::l(2), passes::l(11)),
    ]
}

// [ARC-11]
#[test]
fn an_array_that_gets_an_element_in_each_round_gets_its_room_first() {
    let text = main_of(&passes::simplified(vec![filled(adds_one())]));
    let [length, room, rounds] =
        ["length", "ast_array_with_room", "loop"].map(|what| text.find(what));
    assert!(length.is_some() && length < room && room < rounds, "{text}");
    assert!(!text.contains("array []"), "{text}");
    assert_eq!(text.matches("ast_array_with_room").count(), 1, "{text}");
}

/// `for item in 0..end`: the item is what the variable has in this round, and the next number can be calculated from it.
// [ARC-11]
#[test]
fn a_loop_over_numbers_gives_room_only_if_it_counts_from_the_number_of_this_round() {
    let copy = || passes::define(7, Value::Copy(passes::l(5)));
    for goes_on in [next(5, 8), next(7, 8)] {
        let function = counting(vec![], copy(), goes_on, adds_one());
        let text = main_of(&passes::simplified(vec![function]));
        assert!(text.contains("ast_array_with_room"), "{text}");
    }
    // The copy is from before the loop, so that nobody knows how often it runs.
    let other = passes::define(12, Value::Length(passes::l(0)));
    let function = counting(vec![copy()], other, next(7, 8), adds_one());
    let text = main_of(&passes::simplified(vec![function]));
    assert!(!text.contains("ast_array_with_room"), "{text}");
}

// [ARC-11]
#[test]
fn an_array_that_does_not_get_one_in_each_round_gets_no_room() {
    let sometimes = vec![passes::when(7, adds_one(), vec![])];
    let mut ends_early = vec![passes::when(
        7,
        vec![Statement::Continue(LabelId(0))],
        vec![],
    )];
    ends_early.extend(adds_one());
    let mut stops = vec![passes::when(7, vec![Statement::Break(LabelId(0))], vec![])];
    stops.extend(adds_one());
    for adds in [sometimes, ends_early, stops] {
        let text = main_of(&passes::simplified(vec![filled(adds)]));
        assert!(!text.contains("ast_array_with_room"), "{text}");
    }
}
