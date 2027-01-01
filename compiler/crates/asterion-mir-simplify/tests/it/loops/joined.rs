//! Which loops that hand on an array become one, and what is left of them (decision 0124).

use asterion_abi::{Kind, NumberType};
use asterion_mir::{
    Block, Class, Function, FunctionId, GlobalId, LabelId, Local, LocalId, Operator, Statement,
    Static, StaticId, Taken, Unfit, Value,
};

use crate::loops::room;
use crate::passes;

/// The names of the locals of [`Loops`], by their numbers.
const LOCALS: &str = "items* other empty* array* end zero at inside item one next made types longer* \
                      same* length position within element following sum added more";

/// Two loops: `for item in items { array = array.push(item * item) }` and `for element in array { sum += element }`.
struct Loops {
    /// What the first loop does with each item, whose local is 8, before it adds the local 11.
    first: Vec<Statement>,
    /// What the second loop does with each element, whose local is 18. The sum is 20.
    second: Vec<Statement>,
    /// What comes after both.
    after: Vec<Statement>,
}

fn calculated(operator: Operator, left: u32, right: u32) -> Value {
    Value::Arithmetic {
        operator,
        number: NumberType::I64,
        left: passes::l(left),
        right: passes::l(right),
        unfit: Unfit::Panics(None),
    }
}

fn squares() -> Vec<Statement> {
    vec![passes::define(11, calculated(Operator::Multiply, 8, 8))]
}

fn adds_up() -> Vec<Statement> {
    vec![
        passes::define(21, calculated(Operator::Add, 20, 18)),
        Statement::Set(passes::l(20), passes::l(21)),
    ]
}

fn gives_the_sum() -> Vec<Statement> {
    vec![Statement::Return(passes::l(20))]
}

/// A loop from the local `at` up to `end`. It uses the two locals for its test and the next number.
fn counting(
    label: u32,
    [at, end]: [u32; 2],
    [test, next]: [u32; 2],
    round: Vec<Statement>,
) -> Statement {
    let label = LabelId(label);
    let mut body = vec![
        passes::define(test, room::less(at, end)),
        passes::when(test, vec![], vec![Statement::Break(label)]),
    ];
    body.extend(round);
    let counts = [
        passes::define(next, room::next(at, 9)),
        Statement::Set(passes::l(at), passes::l(next)),
    ];
    body.splice(3..3, counts);
    Statement::Loop(label, Block(body))
}

impl Loops {
    fn function(self) -> Function {
        self.function_with_empty(Value::Array(Vec::new()))
    }

    fn function_with_empty(self, empty: Value) -> Function {
        let element = |local, array, at| {
            passes::define(local, Value::Element(passes::l(array), passes::l(at)))
        };
        let mut first = vec![element(8, 0, 6)];
        first.extend(self.first);
        first.extend([
            passes::define(12, Value::Number(0)),
            passes::define(13, room::push(3, 11, 12)),
            Statement::Set(passes::l(3), passes::l(13)),
        ]);
        let mut second = vec![element(18, 14, 16)];
        second.extend(self.second);
        let mut body = vec![
            passes::define(5, Value::Number(0)),
            passes::define(9, Value::Number(1)),
            passes::define(2, empty),
            passes::define(3, Value::Copy(passes::l(2))),
            passes::define(4, Value::Length(passes::l(0))),
            passes::define(6, Value::Copy(passes::l(5))),
            counting(0, [6, 4], [7, 10], first),
            passes::define(14, Value::Copy(passes::l(3))),
            passes::define(20, Value::Copy(passes::l(5))),
            passes::define(15, Value::Length(passes::l(14))),
            passes::define(16, Value::Copy(passes::l(5))),
            counting(1, [16, 15], [17, 19], second),
        ];
        body.extend(self.after);
        passes::function("main", 2, LOCALS, body)
    }

    /// The function after the simplifier, whose result the check of MIR has looked at.
    fn simplified(self) -> String {
        let other = passes::function("other", 1, "n", vec![Statement::Return(passes::l(0))]);
        // Large enough to stay a function.
        let mut long = other;
        for at in 1..60 {
            long.locals.push(Local {
                name: "m".to_owned(),
                class: Class::Number,
                site: None,
                holds: asterion_mir::Holds::Value,
            });
            let last = LocalId(at - 1);
            let value = calculated(Operator::Add, last.0, last.0);
            long.body.0.insert(
                usize::try_from(at - 1).unwrap(),
                Statement::Let(LocalId(at), value),
            );
        }
        long.body.0.pop();
        long.body.0.push(Statement::Return(LocalId(59)));
        let program = passes::simplified(vec![self.function(), long]);
        program.functions.first().unwrap().to_string()
    }
}

fn plain() -> Loops {
    Loops {
        first: squares(),
        second: adds_up(),
        after: gives_the_sum(),
    }
}

fn loops_in(text: &str) -> usize {
    text.matches("loop '").count()
}

fn call_of_the_other(result: u32, argument: u32) -> Statement {
    let arguments = vec![passes::l(argument)];
    passes::define(
        result,
        Value::Call(FunctionId(1), arguments, Taken::NOTHING),
    )
}

// [ARC-11], [MODE-42]
#[test]
fn two_loops_that_can_panic_become_one_with_the_old_ones_behind_it() {
    let text = plain().simplified();
    let [joined, old] = text
        .split_once("ast_array_with_room")
        .map(<[&str; 2]>::from)
        .unwrap();
    assert_eq!((loops_in(joined), loops_in(old)), (1, 2), "{text}");
    assert_eq!(joined.matches("quietly").count(), 2, "{text}");
    assert!(
        !joined.contains("push") && !old.contains("quietly"),
        "{text}"
    );
}

// [ARC-11]
#[test]
fn loops_of_which_one_can_panic_need_no_second_copy() {
    let Loops { second, after, .. } = plain();
    let same = vec![passes::define(11, Value::Copy(passes::l(8)))];
    let text = Loops {
        first: same,
        second,
        after,
    }
    .simplified();
    assert_eq!(loops_in(&text), 1, "{text}");
    assert!(!text.contains("array") || !text.contains("push"), "{text}");
    assert!(!text.contains("quietly"), "{text}");
}

// [ARC-11], [EFF-30]
#[test]
fn a_loop_that_calls_something_unknown_stays() {
    let mut calls = squares();
    calls.push(call_of_the_other(22, 11));
    let in_the_first = Loops {
        first: calls,
        ..plain()
    };
    let mut calls = adds_up();
    calls.push(call_of_the_other(22, 18));
    let in_the_second = Loops {
        second: calls,
        ..plain()
    };
    for loops in [in_the_first, in_the_second] {
        let text = loops.simplified();
        assert_eq!(loops_in(&text), 2, "{text}");
        assert!(text.contains("push") && !text.contains("quietly"), "{text}");
    }
}

// [ARC-11]
#[test]
fn an_array_that_somebody_reads_again_stays() {
    let after = vec![
        passes::define(22, Value::Length(passes::l(3))),
        Statement::Return(passes::l(22)),
    ];
    let text = Loops { after, ..plain() }.simplified();
    // The fast loop reads the array as it fills it, and the array stays for the length after it. The
    // two loops that can panic stay as well, for when the fast loop stops.
    assert_eq!(loops_in(&text), 3, "{text}");
    assert!(text.contains("push") && text.contains("quietly"), "{text}");
}

// [ARC-11], [MODE-20]
#[test]
fn loops_that_touch_the_same_variable_stay() {
    // The second loop changes the variable from which the first one reads.
    let mut loops = plain().function();
    let Block(body) = &mut loops.body;
    let before = body.remove(8);
    body.insert(2, before);
    let Some(Statement::Loop(_, Block(first))) = body.get_mut(7) else {
        panic!("the first loop is somewhere else");
    };
    first.insert(5, passes::define(22, room::next(20, 8)));
    let used = passes::define(11, calculated(Operator::Multiply, 8, 22));
    let place = first
        .iter()
        .position(|one| matches!(one, Statement::Let(LocalId(11), _)));
    *first.get_mut(place.unwrap()).unwrap() = used;
    let text = passes::simplified(vec![loops]).functions[0].to_string();
    assert_eq!(loops_in(&text), 2, "{text}");
}

// [ARC-11], [MODE-26]
#[test]
fn the_first_loop_runs_to_its_end_before_the_second_one_leaves() {
    let leaves = vec![passes::when(
        18,
        vec![Statement::Return(passes::l(18))],
        vec![],
    )];
    let text = Loops {
        second: leaves,
        ..plain()
    }
    .simplified();
    // The joined one, and inside of it what is left of the first one. Only one of them can panic, so there is no other.
    assert_eq!(loops_in(&text), 2, "{text}");
    assert!(!text.contains("push"), "{text}");
    assert_eq!(text.matches("multiply").count(), 2, "{text}");
}

/// The empty array of a loop result can be a static array of the program.
// [ARC-11], [TYP-84]
#[test]
fn loops_that_fill_an_array_from_a_static_empty_array_become_one() {
    let empty = Static::Array {
        kind: Kind::Numbers,
        elements: Vec::new(),
    };
    let same = vec![passes::define(11, Value::Copy(passes::l(8)))];
    let loops = Loops {
        first: same,
        second: adds_up(),
        after: gives_the_sum(),
    };
    let function = loops.function_with_empty(Value::Static(StaticId(0)));
    let program = passes::simplified_with(vec![function], vec![empty]);
    let text = program.functions.first().unwrap().to_string();
    assert_eq!(loops_in(&text), 1, "{text}");
    assert!(!text.contains("push"), "{text}");
}

/// A loop that reads an array which somebody needs later runs beside the loop that fills it.
// [ARC-11], [TYP-84]
#[test]
fn a_loop_that_reads_an_array_that_stays_runs_beside_the_one_that_fills_it() {
    let after = vec![
        Statement::SetGlobal(GlobalId(0), passes::l(3)),
        Statement::Return(passes::l(20)),
    ];
    let same = vec![passes::define(11, Value::Copy(passes::l(8)))];
    let loops = Loops {
        first: same,
        second: adds_up(),
        after,
    };
    let text = loops.simplified();
    assert_eq!(loops_in(&text), 1, "{text}");
    assert!(text.contains("push") && text.contains("add"), "{text}");
}

/// A loop that can leave early does not run beside the one that fills an array that stays.
// [ARC-11], [TYP-84]
#[test]
fn an_early_end_does_not_join_when_the_array_stays() {
    let after = vec![
        Statement::SetGlobal(GlobalId(0), passes::l(3)),
        Statement::Return(passes::l(20)),
    ];
    let mut second = vec![passes::when(
        18,
        vec![Statement::Return(passes::l(18))],
        vec![],
    )];
    second.extend(adds_up());
    let same = vec![passes::define(11, Value::Copy(passes::l(8)))];
    let loops = Loops {
        first: same,
        second,
        after,
    };
    let text = loops.simplified();
    assert_eq!(loops_in(&text), 2, "{text}");
    assert!(text.contains("push"), "{text}");
}
