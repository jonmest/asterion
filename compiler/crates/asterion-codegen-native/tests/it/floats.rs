//! Numbers with a point in machine code.

use asterion_abi::{Machine, NumberType};
use asterion_mir::{Block, Class, Compared, Comparison, Convention, FloatOperator, Function};
use asterion_mir::{
    Holds, LabelId, Local, LocalId, Operator, Program, Statement, Taken, Unfit, Value,
};
use asterion_span::Cores;

const MACHINES: [Machine; 2] = [Machine::X64, Machine::Arm64];

fn function(parameters: u32, locals: u32, body: Vec<Statement>) -> Program {
    let local = |number| Local {
        name: format!("l{number}"),
        class: Class::Number,
        site: None,
        holds: Holds::Value,
    };
    let function = Function {
        name: "calculates".to_owned(),
        convention: Convention::Code,
        parameters: (0..parameters).map(LocalId).collect(),
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: (0..locals).map(local).collect(),
        body: Block(body),
    };
    Program {
        functions: vec![function],
        ..Program::default()
    }
}

// [TYP-47]
#[test]
fn a_sum_stays_in_its_register_in_a_loop() {
    let [step, limit, sum, next, goes_on] = [0, 1, 2, 3, 4].map(LocalId);
    for number in [NumberType::F64, NumberType::F32] {
        let add = Value::Arithmetic {
            operator: Operator::Add,
            number,
            left: sum,
            right: step,
            unfit: Unfit::Panics(None),
        };
        let is_less = Value::Compare {
            operator: Comparison::Less,
            compared: Compared::Number(number),
            left: next,
            right: limit,
        };
        let label = LabelId(0);
        let round = Block(vec![
            Statement::Let(next, add),
            Statement::Set(sum, next),
            Statement::Let(goes_on, is_less),
            Statement::If {
                condition: goes_on,
                then: Block::default(),
                otherwise: Block(vec![Statement::Break(label)]),
            },
        ]);
        let body = vec![
            Statement::Let(sum, Value::Number(0)),
            Statement::Loop(label, round),
            Statement::Return(sum),
        ];
        let program = function(2, 5, body);
        for machine in MACHINES {
            let text = asterion_codegen_native::clif(&program, machine).unwrap();
            let (code, _) = text.split_once("; instructions").unwrap();
            let (before, after) = code.split_once("fadd").unwrap();
            let (inside, end) = after.split_once("fcmp").unwrap();
            // The parameters come as words, and the result goes as one.
            let moves = [before, inside, end].map(|code| code.matches("bitcast").count());
            assert_eq!(moves, [2, 0, 1], "{code}");
        }
    }
}

// [TYP-47], [ARC-18]
#[test]
fn every_operation_has_code_on_every_machine() {
    let operators = [
        FloatOperator::Sqrt,
        FloatOperator::Abs,
        FloatOperator::Floor,
        FloatOperator::Ceil,
        FloatOperator::Trunc,
        FloatOperator::IsNan,
        FloatOperator::IsFinite,
    ];
    let comparisons = [
        Comparison::Equal,
        Comparison::NotEqual,
        Comparison::Less,
        Comparison::LessOrEqual,
        Comparison::Greater,
        Comparison::GreaterOrEqual,
    ];
    let [left, right, result] = [0, 1, 2].map(LocalId);
    for number in [NumberType::F64, NumberType::F32] {
        let ones = operators.map(|operator| Value::Float {
            operator,
            number,
            operand: left,
        });
        let twos = comparisons.map(|operator| Value::Compare {
            operator,
            compared: Compared::Number(number),
            left,
            right,
        });
        for value in ones.into_iter().chain(twos) {
            let said = format!("{value:?}");
            let body = vec![Statement::Let(result, value), Statement::Return(result)];
            let program = function(2, 3, body);
            for machine in MACHINES {
                let made = asterion_codegen_native::compile(&program, machine, Cores::ONE);
                assert!(made.is_ok(), "{said} for {machine:?}: {:?}", made.err());
            }
        }
    }
}
