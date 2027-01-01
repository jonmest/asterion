//! What Cranelift takes out of a loop.

use asterion_abi::{Machine, NumberType};
use asterion_mir::{Block, Class, Compared, Comparison, Convention, Function, Holds, LabelId};
use asterion_mir::{Local, LocalId, Operator, Program, Statement, Taken, Value};

const USIZE: NumberType = NumberType::Usize;

/// A function that adds the elements of an array, as the lowering writes a `for` over it.
fn total() -> Function {
    let [array, length, position, sum, inside, element, one] = [0, 1, 2, 3, 4, 5, 6].map(LocalId);
    let [next, added] = [7, 8].map(LocalId);
    let add = |left: LocalId, right: LocalId| Value::Wrapping {
        operator: Operator::Add,
        number: USIZE,
        left,
        right,
    };
    let is_inside = Value::Compare {
        operator: Comparison::Less,
        compared: Compared::Number(USIZE),
        left: position,
        right: length,
    };
    let label = LabelId(0);
    let round = Block(vec![
        Statement::Let(inside, is_inside),
        Statement::If {
            condition: inside,
            then: Block::default(),
            otherwise: Block(vec![Statement::Break(label)]),
        },
        Statement::Let(element, Value::Element(array, position)),
        Statement::Let(next, add(position, one)),
        Statement::Set(position, next),
        Statement::Let(added, add(sum, element)),
        Statement::Set(sum, added),
    ]);
    let names = [
        "array", "length", "position", "sum", "inside", "element", "one", "next", "added",
    ];
    let local = |name: &str| Local {
        name: name.to_owned(),
        class: if name == "array" {
            Class::Object
        } else {
            Class::Number
        },
        site: None,
        holds: Holds::Value,
    };
    Function {
        name: "total".to_owned(),
        convention: Convention::Code,
        parameters: vec![array],
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: names.map(local).into(),
        body: Block(vec![
            Statement::Let(length, Value::Length(array)),
            Statement::Let(position, Value::Number(0)),
            Statement::Let(sum, Value::Number(0)),
            Statement::Let(one, Value::Number(1)),
            Statement::Loop(label, round),
            Statement::Return(sum),
        ]),
    }
}

// [ARC-11]
#[test]
fn the_address_of_the_elements_is_read_once_before_the_loop() {
    let program = Program {
        functions: vec![total()],
        ..Program::default()
    };
    for machine in [Machine::X64, Machine::Arm64] {
        let text = asterion_codegen_native::clif(&program, machine).unwrap();
        let (code, _) = text.split_once("; instructions").unwrap();
        let (before, inside) = code.split_once("block1(").unwrap();
        let reads = |code: &str| code.matches("readonly").count();
        assert_eq!((reads(before), reads(inside)), (1, 0), "{code}");
    }
}

// [ARC-11]
#[test]
fn a_loop_branch_tests_its_comparison_without_making_a_word() {
    let program = Program {
        functions: vec![total()],
        ..Program::default()
    };
    for machine in [Machine::X64, Machine::Arm64] {
        let text = asterion_codegen_native::clif(&program, machine).unwrap();
        let (code, _) = text.split_once("; instructions").unwrap();
        assert!(!code.contains("uextend"), "{machine:?}: {code}");
    }
}

/// A function that counts while `i + 1` is below the length, with a checked bound and index.
fn up_to_length(number: NumberType, operator: Comparison) -> Function {
    let [
        array,
        i,
        one_a,
        tmp,
        length,
        cond,
        one_b,
        again,
        bound,
        none,
        one_c,
        next,
    ] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].map(LocalId);
    let label = LabelId(0);
    let add = |left, right| Value::Arithmetic {
        operator: Operator::Add,
        number,
        left,
        right,
        unfit: asterion_mir::Unfit::Panics(None),
    };
    let less = |left, right| Value::Compare {
        operator: Comparison::Less,
        compared: Compared::Number(number),
        left,
        right,
    };
    let body = Block(vec![
        Statement::Let(one_a, Value::Number(1)),
        Statement::Let(tmp, add(i, one_a)),
        Statement::Let(length, Value::Length(array)),
        Statement::Let(
            cond,
            Value::Compare {
                operator,
                compared: Compared::Number(number),
                left: tmp,
                right: length,
            },
        ),
        Statement::If {
            condition: cond,
            then: Block(vec![
                Statement::Let(one_b, Value::Number(1)),
                Statement::Let(again, add(i, one_b)),
                Statement::Let(bound, less(again, length)),
                Statement::If {
                    condition: bound,
                    then: Block::default(),
                    otherwise: Block(vec![Statement::Let(
                        none,
                        Value::Runtime(
                            asterion_abi::RuntimeFunction::NoElement,
                            vec![again, length],
                        ),
                    )]),
                },
                Statement::Let(one_c, Value::Number(1)),
                Statement::Let(next, add(i, one_c)),
                Statement::Set(i, next),
            ]),
            otherwise: Block(vec![Statement::Break(label)]),
        },
    ]);
    let names = [
        "array", "i", "one_a", "tmp", "length", "cond", "one_b", "again", "bound", "none", "one_c",
        "next",
    ];
    let local = |name: &str| Local {
        name: name.to_owned(),
        class: if name == "array" {
            Class::Object
        } else {
            Class::Number
        },
        site: None,
        holds: Holds::Value,
    };
    Function {
        name: "up_to_length".to_owned(),
        convention: Convention::Code,
        parameters: vec![array],
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: names.map(local).into(),
        body: Block(vec![
            Statement::Let(i, Value::Number(0)),
            Statement::Loop(label, body),
            Statement::Return(i),
        ]),
    }
}

// [TYP-43]
#[test]
fn a_loop_bound_removes_the_bounds_and_overflow_checks_that_it_proves() {
    let program = Program {
        functions: vec![up_to_length(USIZE, Comparison::Less)],
        ..Program::default()
    };
    for machine in [Machine::X64, Machine::Arm64] {
        let text = asterion_codegen_native::clif(&program, machine).unwrap();
        let (code, _) = text.split_once("; instructions").unwrap();
        assert!(!code.contains("call_indirect"), "{machine:?}: {code}");
    }
}

// [TYP-43]
#[test]
fn a_loop_bound_that_allows_the_end_keeps_the_check() {
    let program = Program {
        functions: vec![up_to_length(USIZE, Comparison::LessOrEqual)],
        ..Program::default()
    };
    for machine in [Machine::X64, Machine::Arm64] {
        let text = asterion_codegen_native::clif(&program, machine).unwrap();
        let (code, _) = text.split_once("; instructions").unwrap();
        assert!(code.contains("call_indirect"), "{machine:?}: {code}");
    }
}
