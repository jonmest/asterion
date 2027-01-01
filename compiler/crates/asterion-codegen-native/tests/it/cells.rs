//! What the code generator writes in place for the cell operations.

use asterion_abi::{Machine, RuntimeFunction};
use asterion_mir::{Block, Class, Convention, Function, Holds, Local, LocalId, Program};
use asterion_mir::{Statement, Taken, Value};
use asterion_span::Cores;

const MACHINES: [Machine; 2] = [Machine::X64, Machine::Arm64];

/// A function with the three cell operations, on values of `class`.
fn cell_operations(class: Class) -> Program {
    let parameter = |name: &str| Local {
        name: name.to_owned(),
        class,
        site: None,
        holds: Holds::Value,
    };
    let number = |name: &str| Local {
        name: name.to_owned(),
        class: Class::Number,
        site: None,
        holds: Holds::Value,
    };
    let [cell, value, before, after, types] = [0, 1, 2, 3, 4].map(LocalId);
    let [now, swapped, replaced] = [5, 6, 7].map(LocalId);
    let locals = [
        parameter("cell"),
        parameter("value"),
        parameter("before"),
        parameter("after"),
        number("types"),
        parameter("now"),
        parameter("swapped"),
        number("replaced"),
    ];
    let function = Function {
        name: "uses_cells".to_owned(),
        convention: Convention::Code,
        parameters: vec![cell, value, before, after, types],
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: locals.into(),
        body: Block(vec![
            Statement::Let(now, Value::Runtime(RuntimeFunction::CellRead, vec![cell])),
            Statement::Let(
                swapped,
                Value::Runtime(RuntimeFunction::CellSwap, vec![cell, value]),
            ),
            Statement::Let(
                replaced,
                Value::Runtime(RuntimeFunction::CellReplace, vec![cell, before, after]),
            ),
            Statement::Return(replaced),
        ]),
    };
    Program {
        functions: vec![function],
        ..Program::default()
    }
}

// [ARC-18]
#[test]
fn every_cell_operation_has_code_for_objects_and_numbers_on_every_machine() {
    let unknown = Class::Unknown {
        types: LocalId(4),
        bit: 0,
    };
    for class in [Class::Object, Class::Number, unknown] {
        let program = cell_operations(class);
        for machine in MACHINES {
            let made = asterion_codegen_native::compile(&program, machine, Cores::ONE);
            assert!(made.is_ok(), "{class:?} for {machine:?}: {:?}", made.err());
        }
    }
}
