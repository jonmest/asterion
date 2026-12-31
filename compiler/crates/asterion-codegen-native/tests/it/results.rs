//! How many words a function can give back. The code for each machine is made here, also where it cannot run.

use asterion_abi::{Machine, NumberType, RESULT_WORDS};
use asterion_codegen_native::Problem;
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Holds, Local, LocalId, Operator, Program,
    Statement, Taken, Unfit, Value,
};
use asterion_span::Cores;

fn function(name: &str, locals: u32, further: usize, body: Vec<Statement>) -> Function {
    let local = |at: u32| Local {
        name: format!("word{at}"),
        class: Class::Number,
        site: None,
        holds: Holds::Value,
    };
    Function {
        name: name.to_owned(),
        convention: Convention::Code,
        parameters: Vec::new(),
        taken: Taken::NOTHING,
        further: vec![Class::Number; further],
        locals: (0..locals).map(local).collect(),
        body: Block(body),
    }
}

/// Compiles a function that gives back this many words, and one that takes them. Every second word is a number with a
/// point.
fn compiled(words: usize, machine: Machine) -> Result<Vec<u8>, Problem> {
    let count = u32::try_from(words).unwrap();
    let value = |at: u32| {
        if at.is_multiple_of(2) {
            return Value::Number(at.into());
        }
        Value::Arithmetic {
            operator: Operator::Add,
            number: NumberType::F64,
            left: LocalId(at - 1),
            right: LocalId(at - 1),
            unfit: Unfit::Panics(None),
        }
    };
    let mut gives: Vec<Statement> = (0..count)
        .map(|at| Statement::Let(LocalId(at), value(at)))
        .collect();
    gives.push(Statement::Further((1..count).map(LocalId).collect()));
    gives.push(Statement::Return(LocalId(0)));
    let call = Value::Call(FunctionId(1), Vec::new(), Taken::NOTHING);
    let mut takes = vec![Statement::Let(LocalId(0), call)];
    takes.extend(
        (1..count).map(|at| Statement::Let(LocalId(at), Value::Further(LocalId(0), at - 1))),
    );
    takes.push(Statement::Return(LocalId(count - 1)));
    let program = Program {
        functions: vec![
            function("takes", count, 0, takes),
            function("gives", count, words - 1, gives),
        ],
        ..Program::default()
    };
    asterion_codegen_native::compile(&program, machine, Cores::ONE)
}

// [ARC-18]
#[test]
fn a_function_can_give_back_as_many_words_as_the_simplifier_makes_of_an_object() {
    for machine in Machine::ALL {
        for words in 2..=RESULT_WORDS {
            compiled(words, machine)
                .unwrap_or_else(|problem| panic!("{machine:?}, {words} words: {problem}"));
        }
    }
}

// [ARC-18]
#[test]
fn a_machine_has_as_many_registers_for_results_as_we_say() {
    for machine in Machine::ALL {
        // One has the stop signal.
        let most = machine.result_registers() - 1;
        assert!(compiled(most, machine).is_ok(), "{machine:?}");
        let refused = compiled(most + 1, machine);
        assert!(
            matches!(refused, Err(Problem::Refused { .. })),
            "{machine:?}"
        );
    }
}
