//! Code that Cranelift refuses, which is a mistake of the compiler and never one of the program.

use asterion_codegen_native::Problem;

use asterion_abi::Machine;
use asterion_mir::{Block, Class, Convention, Function, FunctionId, Local, LocalId};
use asterion_mir::{Holds, Program, Statement, Taken, Value};
use asterion_span::Cores;

fn function(name: &str, parameters: Vec<LocalId>, first: Value) -> Function {
    let local = |name: &str| Local {
        name: name.to_owned(),
        class: Class::Number,
        site: None,
        holds: Holds::Value,
    };
    Function {
        name: name.to_owned(),
        convention: Convention::Code,
        parameters,
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: ["result", "given"].map(local).into(),
        body: Block(vec![
            Statement::Let(LocalId(0), first),
            Statement::Return(LocalId(0)),
        ]),
    }
}

// [ARC-18]
#[test]
fn a_call_with_an_argument_too_many_is_refused_in_every_build() {
    // The machine would run it: only the check of what Cranelift gets finds it, and that is on in a
    // release build too.
    let program = Program {
        functions: vec![
            function("fine", Vec::new(), Value::Number(1)),
            function(
                "wrong",
                Vec::new(),
                Value::Call(FunctionId(0), vec![LocalId(1)], Taken::NOTHING),
            ),
        ],
        ..Program::default()
    };
    let refused = asterion_codegen_native::compile(&program, Machine::X64, Cores::ONE);
    let Err(Problem::Refused { function, message }) = refused else {
        panic!("it was compiled")
    };
    assert_eq!(function, "wrong");
    assert!(message.contains("mismatched argument count"), "{message}");
}
