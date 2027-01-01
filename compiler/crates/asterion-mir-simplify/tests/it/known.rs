//! What is known of a variable after it was set.

use asterion_abi::NumberType;
use asterion_mir::{
    Block, Compared, Comparison, GlobalId, LabelId, Operator, Statement, Unfit, Value,
};

use crate::passes;

fn equal(left: u32, right: u32) -> Value {
    Value::Compare {
        operator: Comparison::Equal,
        compared: Compared::Word,
        left: passes::l(left),
        right: passes::l(right),
    }
}

/// Sets variable 2 to parameter 0, then does `between`, and returns whether both are equal.
fn after(between: Vec<Statement>) -> String {
    let mut body = vec![
        Statement::Declare(passes::l(2)),
        Statement::Set(passes::l(2), passes::l(0)),
    ];
    body.extend(between);
    body.push(passes::define(3, equal(2, 0)));
    body.push(Statement::Return(passes::l(3)));
    let main = passes::function("main", 2, "first second variable is_equal step*", body);
    let program = passes::simplified(vec![main]);
    program.functions.first().unwrap().to_string()
}

// [ARC-11]
#[test]
fn a_variable_is_what_it_was_set_to() {
    let text = after(vec![]);
    assert!(!text.contains("compare"), "{text}");
}

// [ARC-11]
#[test]
fn a_variable_that_a_branch_or_a_round_sets_again_is_not() {
    let again = || Statement::Set(passes::l(2), passes::l(1));
    let text = after(vec![passes::when(1, vec![again()], vec![])]);
    assert!(text.contains("compare"), "{text}");

    let round = vec![
        passes::define(4, Value::Global(GlobalId(0))),
        passes::define(5, Value::CallClosure(passes::l(4), vec![passes::l(2)])),
        again(),
        passes::when(5, vec![Statement::Break(LabelId(1))], vec![]),
    ];
    let body = vec![
        Statement::Declare(passes::l(2)),
        Statement::Set(passes::l(2), passes::l(0)),
        Statement::Loop(
            LabelId(1),
            Block(
                [
                    vec![
                        passes::define(3, equal(2, 0)),
                        passes::when(3, vec![Statement::Return(passes::l(1))], vec![]),
                    ],
                    round,
                ]
                .concat(),
            ),
        ),
        Statement::Return(passes::l(0)),
    ];
    let locals = "first second variable is_equal step* ends";
    let main = passes::function("main", 2, locals, body);
    let program = passes::simplified(vec![main]);
    let text = program.functions.first().unwrap().to_string();
    assert!(text.contains("compare"), "{text}");
}

/// Sets variable 2 to what `values` gives in the two branches of an `if`, asks whether it is `first`, and if it is not,
/// whether it is `second`. Gives back how many comparisons are left, and the text.
fn asked(values: [Value; 2], first: u64, second: u64) -> (usize, String) {
    let [one, other] = values;
    let set = |value| {
        vec![
            passes::define(4, value),
            Statement::Set(passes::l(2), passes::l(4)),
        ]
    };
    let mut code = set(other);
    for statement in &mut code {
        // Each local gets its value in one place.
        if let Statement::Let(local, _) | Statement::Set(_, local) = statement {
            *local = passes::l(5);
        }
    }
    let give = |number| {
        vec![
            passes::define(number, Value::Number(number.into())),
            Statement::Return(passes::l(number)),
        ]
    };
    let ask = vec![
        passes::define(8, Value::Number(second)),
        passes::define(9, equal(2, 8)),
        passes::when(9, give(11), give(12)),
    ];
    let body = vec![
        Statement::Declare(passes::l(2)),
        passes::when(0, set(one), code),
        passes::define(3, Value::CallClosure(passes::l(1), vec![])),
        passes::define(6, Value::Number(first)),
        passes::define(7, equal(2, 6)),
        passes::when(7, give(10), ask),
    ];
    let locals =
        "chosen step* variable done one other six is_first eight is_second ten eleven twelve";
    let main = passes::function("main", 2, locals, body);
    let program = passes::simplified(vec![main]);
    let text = program.functions.first().unwrap().to_string();
    (text.matches("compare").count(), text)
}

// [ARC-11]
#[test]
fn a_variable_that_is_zero_or_one_is_asked_once() {
    let (count, text) = asked([Value::Number(1), Value::Number(0)], 1, 0);
    assert!(count == 0 && !text.contains("number 12"), "{text}");
}

// [ARC-11]
#[test]
fn a_variable_that_is_zero_or_one_is_not_two() {
    let (_, text) = asked([Value::Number(1), Value::Number(0)], 2, 1);
    assert!(!text.contains("number 10"), "{text}");
    assert!(
        text.contains("number 11") && text.contains("number 12"),
        "{text}"
    );
}

// [ARC-11]
#[test]
fn a_variable_that_can_be_more_is_asked_each_time() {
    let (_, text) = asked([Value::Number(3), Value::Number(0)], 1, 0);
    assert!(
        text.contains("number 11") && text.contains("number 12"),
        "{text}"
    );
}

// [ARC-11]
#[test]
fn a_comparison_that_a_branch_has_known_is_not_asked_again() {
    let body = vec![
        passes::define(2, equal(0, 1)),
        passes::when(
            2,
            vec![
                passes::define(3, equal(0, 1)),
                passes::when(
                    3,
                    vec![
                        passes::define(4, Value::Number(1)),
                        Statement::Return(passes::l(4)),
                    ],
                    vec![
                        passes::define(5, Value::Number(2)),
                        Statement::Return(passes::l(5)),
                    ],
                ),
            ],
            vec![
                passes::define(6, Value::Number(3)),
                Statement::Return(passes::l(6)),
            ],
        ),
    ];
    let main = passes::function("main", 2, "first second outer inner one two three", body);
    let program = passes::simplified(vec![main]);
    let text = program.functions.first().unwrap().to_string();
    assert_eq!(text.matches("compare").count(), 1, "{text}");
    assert!(!text.contains("number 2"), "{text}");
    assert!(
        text.contains("number 1") && text.contains("number 3"),
        "{text}"
    );
}

// [ARC-11]
#[test]
fn a_comparison_that_a_branch_has_refused_is_known_false_inside() {
    let body = vec![
        passes::define(2, equal(0, 1)),
        passes::when(
            2,
            vec![
                passes::define(4, Value::Number(1)),
                Statement::Return(passes::l(4)),
            ],
            vec![
                passes::define(3, equal(0, 1)),
                passes::when(
                    3,
                    vec![
                        passes::define(5, Value::Number(2)),
                        Statement::Return(passes::l(5)),
                    ],
                    vec![
                        passes::define(6, Value::Number(3)),
                        Statement::Return(passes::l(6)),
                    ],
                ),
            ],
        ),
    ];
    let main = passes::function("main", 2, "first second outer inner one two three", body);
    let program = passes::simplified(vec![main]);
    let text = program.functions.first().unwrap().to_string();
    assert_eq!(text.matches("compare").count(), 1, "{text}");
    assert!(!text.contains("number 2"), "{text}");
    assert!(
        text.contains("number 1") && text.contains("number 3"),
        "{text}"
    );
}

/// The variable has the one reference of the stop once it was set, so what reads the variable must not read the stop.
// [ARC-19], [EFF-13]
#[test]
fn the_value_of_a_stop_that_a_variable_has_goes_on_once() {
    let then = vec![
        Statement::Set(passes::l(2), passes::l(5)),
        Statement::Set(passes::l(3), passes::l(6)),
        passes::define(7, equal(3, 0)),
        passes::when(7, vec![Statement::Return(passes::l(2))], vec![]),
        passes::define(8, Value::Copy(passes::l(2))),
        passes::define(9, Value::Copy(passes::l(3))),
        Statement::Unwind {
            value: passes::l(8),
            signal: passes::l(9),
        },
    ];
    let body = vec![
        Statement::Declare(passes::l(2)),
        Statement::Declare(passes::l(3)),
        passes::define(4, Value::CallClosure(passes::l(1), vec![])),
        Statement::Stopped {
            value: passes::l(5),
            signal: passes::l(6),
            then: Block(then),
        },
        Statement::Set(passes::l(2), passes::l(4)),
        Statement::Set(passes::l(3), passes::l(4)),
        passes::define(10, equal(3, 0)),
        passes::when(10, vec![Statement::Return(passes::l(0))], vec![]),
        Statement::Return(passes::l(2)),
    ];
    let locals = "token step* result signal called stopped with is_own value again asked";
    let main = passes::function("main", 2, locals, body);
    // The check of MIR runs on it, and refuses a value of a stop that goes on twice.
    let text = passes::simplified(vec![main])
        .functions
        .first()
        .unwrap()
        .to_string();
    assert!(text.contains("unwind") && text.contains("set "), "{text}");
}

/// `return first % divisor`
fn remainder(number: NumberType, divisor: u64) -> String {
    let value = Value::Arithmetic {
        operator: Operator::Remainder,
        number,
        left: passes::l(0),
        right: passes::l(1),
        unfit: Unfit::Panics(None),
    };
    let body = vec![
        passes::define(1, Value::Number(divisor)),
        passes::define(2, value),
        Statement::Return(passes::l(2)),
    ];
    let main = passes::function("main", 1, "first divisor rest", body);
    let program = passes::simplified(vec![main]);
    program.functions.first().unwrap().to_string()
}

/// Then it cannot panic, and a step can go on over it.
// [TYP-43], [ARC-11]
#[test]
fn a_remainder_by_a_power_of_two_is_the_lowest_bits() {
    for (divisor, mask) in [(1u64, 0), (2, 1), (8, 7), (1 << 31, 2_147_483_647)] {
        for number in [NumberType::U32, NumberType::U64, NumberType::Usize] {
            let text = remainder(number, divisor);
            assert!(!text.contains("remainder"), "{text}");
            assert!(text.contains(&format!("= number {mask}\n")), "{text}");
        }
    }
}

// [TYP-43]
#[test]
fn a_remainder_with_a_sign_or_by_another_number_stays() {
    // The remainder of -3 by 2 is -1, and its lowest bit is 1.
    let signed = [(NumberType::I32, 2), (NumberType::I64, 8)];
    let others = [0, 3, 6, 10].map(|divisor| (NumberType::Usize, divisor));
    for (number, divisor) in signed.into_iter().chain(others) {
        let text = remainder(number, divisor);
        assert!(text.contains("remainder"), "{text}");
    }
}

/// `return first % divisor == tested`
fn zero_test(number: NumberType, divisor: u64, operator: Comparison, tested: u64) -> String {
    let value = Value::Arithmetic {
        operator: Operator::Remainder,
        number,
        left: passes::l(0),
        right: passes::l(1),
        unfit: Unfit::Panics(None),
    };
    let comparison = Value::Compare {
        operator,
        compared: Compared::Number(number),
        left: passes::l(2),
        right: passes::l(3),
    };
    let body = vec![
        passes::define(1, Value::Number(divisor)),
        passes::define(2, value),
        passes::define(3, Value::Number(tested)),
        passes::define(4, comparison),
        Statement::Return(passes::l(4)),
    ];
    let main = passes::function("main", 1, "first divisor rest zero answer", body);
    let program = passes::simplified(vec![main]);
    program.functions.first().unwrap().to_string()
}

// [TYP-43], [ARC-11]
#[test]
fn a_signed_remainder_compared_with_zero_is_the_lowest_bits() {
    for (divisor, mask) in [(1u64, 0), (2, 1), (8, 7), (1 << 30, (1 << 30) - 1)] {
        for number in [NumberType::I32, NumberType::I64] {
            for operator in [Comparison::Equal, Comparison::NotEqual] {
                let text = zero_test(number, divisor, operator, 0);
                assert!(!text.contains("remainder"), "{text}");
                assert!(
                    text.contains("and i32") || text.contains("and i64"),
                    "{text}"
                );
                assert!(text.contains(&format!("= number {mask}\n")), "{text}");
            }
        }
    }
}

// [TYP-43]
#[test]
fn a_signed_remainder_compared_with_anything_else_or_used_more_stays() {
    for (number, divisor, tested) in [
        (NumberType::I64, 2, 1),
        (NumberType::I32, 8, 1),
        (NumberType::I64, 3, 0),
        (NumberType::I32, 0, 0),
    ] {
        let text = zero_test(number, divisor, Comparison::Equal, tested);
        assert!(text.contains("remainder"), "{text}");
    }
    for operator in [Comparison::Less, Comparison::GreaterOrEqual] {
        let text = zero_test(NumberType::I64, 2, operator, 0);
        assert!(text.contains("remainder"), "{text}");
    }
}

// [ARC-11]
#[test]
fn a_comparison_of_a_variable_that_changes_is_asked_again() {
    let body = vec![
        passes::define(5, Value::Number(7)),
        passes::define(2, equal(0, 1)),
        passes::when(
            2,
            vec![
                Statement::Set(passes::l(0), passes::l(5)),
                passes::define(3, equal(0, 1)),
                passes::when(
                    3,
                    vec![
                        passes::define(4, Value::Number(1)),
                        Statement::Return(passes::l(4)),
                    ],
                    vec![
                        passes::define(6, Value::Number(2)),
                        Statement::Return(passes::l(6)),
                    ],
                ),
            ],
            vec![
                passes::define(7, Value::Number(3)),
                Statement::Return(passes::l(7)),
            ],
        ),
    ];
    let locals = "first second outer inner one changed two three";
    let main = passes::function("main", 2, locals, body);
    let program = passes::simplified(vec![main]);
    let text = program.functions.first().unwrap().to_string();
    assert_eq!(text.matches("compare").count(), 2, "{text}");
}
