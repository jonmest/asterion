//! Where the code of functions is in the image.

use asterion_abi::{Header, Machine, NumberType};
use asterion_mir::{Holds, Taken};
use std::num::NonZeroUsize;

use asterion_mir::{Block, Class, Comparison, Convention, Function, FunctionId, Local, LocalId};
use asterion_mir::{Compared, Operator, Program, Statement, Static, Test, Value};
use asterion_mir::{LabelId, StaticId};
use asterion_span::Cores;

const I64: NumberType = NumberType::I64;

fn local(name: &str) -> Local {
    Local {
        name: name.to_owned(),
        class: Class::Number,
        site: None,
        holds: Holds::Value,
    }
}

/// A function that gives back a number.
fn constant(name: &str, number: u64) -> Function {
    Function {
        name: name.to_owned(),
        convention: Convention::Code,
        parameters: Vec::new(),
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: vec![local("number")],
        body: Block(vec![
            Statement::Let(LocalId(0), Value::Number(number)),
            Statement::Return(LocalId(0)),
        ]),
    }
}

/// A function that counts to a number and gives it back.
fn counting(name: &str, to: u64) -> Function {
    let wrapping = Value::Wrapping {
        operator: Operator::Add,
        number: I64,
        left: LocalId(0),
        right: LocalId(1),
    };
    let compared = Value::Compare {
        operator: Comparison::Less,
        compared: Compared::Number(I64),
        left: LocalId(2),
        right: LocalId(3),
    };
    let label = LabelId(0);
    let round = Block(vec![
        Statement::Let(LocalId(2), wrapping),
        Statement::Set(LocalId(0), LocalId(2)),
        Statement::Let(LocalId(4), compared),
        Statement::If {
            condition: LocalId(4),
            then: Block::default(),
            otherwise: Block(vec![Statement::Break(label)]),
        },
    ]);
    Function {
        name: name.to_owned(),
        convention: Convention::Code,
        parameters: Vec::new(),
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: ["count", "one", "next", "end", "more"].map(local).into(),
        body: Block(vec![
            Statement::Let(LocalId(0), Value::Number(0)),
            Statement::Let(LocalId(1), Value::Number(1)),
            Statement::Let(LocalId(3), Value::Number(to)),
            Statement::Declare(LocalId(2)),
            Statement::Loop(label, round),
            Statement::Return(LocalId(0)),
        ]),
    }
}

/// A program whose tests are the functions, so that the image says where they are.
fn program(functions: Vec<Function>) -> Program {
    let tests = (0..functions.len())
        .map(|position| Test {
            module: StaticId(0),
            name: StaticId(0),
            function: FunctionId(u32::try_from(position).unwrap_or_default()),
        })
        .collect();
    Program {
        functions,
        statics: vec![Static::Text("test".to_owned())],
        tests,
        sites: Vec::new(),
        ..Program::default()
    }
}

/// The place of each function in the image, from the table of tests in its header.
fn places(image: &[u8]) -> Vec<u64> {
    let header = Header::read(image).unwrap();
    let word = |at: u64| {
        let at = usize::try_from(at).unwrap_or_default();
        u64::from_le_bytes(image[at..at + 8].try_into().unwrap())
    };
    (0..header.test_count)
        .map(|position| word(header.tests + 24 * position + 16))
        .collect()
}

// [TST-17]
#[test]
fn every_function_starts_at_a_multiple_of_32_bytes() {
    let mut functions = Vec::new();
    for position in 0..9 {
        functions.push(constant("plain", position));
        functions.push(counting("loop", 100 + position));
    }
    let image =
        asterion_codegen_native::compile(&program(functions), Machine::X64, Cores::ONE).unwrap();
    let places = places(&image);
    assert_eq!(places.len(), 18);
    for place in places {
        assert_eq!(place % 32, 0, "{place:#x}");
    }
}

// [ARC-25]
#[test]
fn the_image_is_the_same_with_one_processor_and_with_many() {
    let functions = (0..100).flat_map(|position| {
        // Functions that take different times, so that they are ready in another order.
        [constant("plain", position), counting("loop", position)]
    });
    let program = program(functions.collect());
    for machine in Machine::ALL {
        let one = asterion_codegen_native::compile(&program, machine, Cores::ONE).unwrap();
        for count in [2, 5, 64] {
            let many = Cores::new(NonZeroUsize::new(count).unwrap());
            let many = asterion_codegen_native::compile(&program, machine, many).unwrap();
            assert!(one == many, "{} with {count} processors", machine.name());
        }
    }
}
