//! Constant division in machine code.

use asterion_abi::{Machine, NumberType};
use asterion_mir::{
    Block, Class, Compared, Comparison, Convention, Function, Holds, Local, LocalId, Operator,
    Program, Statement, Taken, Unfit, Value,
};

fn function(body: Vec<Statement>) -> Program {
    let local = |at| Local {
        name: format!("l{at}"),
        class: Class::Number,
        site: None,
        holds: Holds::Value,
    };
    let function = Function {
        name: "divided".to_owned(),
        convention: Convention::Code,
        parameters: vec![LocalId(0), LocalId(1)],
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: (0..6).map(local).collect(),
        body: Block(body),
    };
    Program {
        functions: vec![function],
        ..Program::default()
    }
}

fn known_division(number: NumberType, divisor: u64, operator: Operator) -> Program {
    let [x, d, value, cond, q] = [0, 1, 2, 3, 4].map(LocalId);
    let body = vec![
        Statement::Let(value, Value::Number(divisor)),
        Statement::Let(
            cond,
            Value::Compare {
                operator: Comparison::Equal,
                compared: Compared::Number(number),
                left: d,
                right: value,
            },
        ),
        Statement::If {
            condition: cond,
            then: Block(vec![
                Statement::Let(
                    q,
                    Value::Arithmetic {
                        operator,
                        number,
                        left: x,
                        right: d,
                        unfit: Unfit::Panics(None),
                    },
                ),
                Statement::Return(q),
            ]),
            otherwise: Block(vec![Statement::Return(x)]),
        },
    ];
    function(body)
}

// [TYP-44]
#[test]
fn a_divisor_that_facts_know_has_no_division_instruction() {
    let cases = [
        (NumberType::I64, 7u64, Operator::Divide),
        (NumberType::I64, 7u64, Operator::Remainder),
        (NumberType::U64, 7u64, Operator::Divide),
        (NumberType::U64, 7u64, Operator::Remainder),
        (NumberType::I32, (-3_i64).cast_unsigned(), Operator::Divide),
        (NumberType::U32, 100u64, Operator::Remainder),
    ];
    for (number, divisor, operator) in cases {
        let program = known_division(number, divisor, operator);
        for machine in [Machine::X64, Machine::Arm64] {
            let text = asterion_codegen_native::clif(&program, machine).unwrap();
            let (code, _) = text.split_once("; instructions").unwrap();
            assert!(code.contains("umulhi"), "{machine:?}: {code}");
            for bad in ["sdiv", "srem", "udiv", "urem"] {
                assert!(!code.contains(bad), "{machine:?} has {bad}: {code}");
            }
        }
    }
}
