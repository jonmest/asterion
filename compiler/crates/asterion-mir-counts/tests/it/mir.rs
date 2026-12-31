//! Small pieces for writing MIR by hand.

use asterion_abi::RuntimeFunction;
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, LabelId, Local, LocalId, Program, Statement,
    Static, StaticId, Value,
};
use asterion_mir::{Holds, Taken};
use asterion_mir_verify::Stage;
use asterion_span::Cores;

/// A local by its number.
pub(crate) fn l(id: u32) -> LocalId {
    LocalId(id)
}

/// A label by its number.
pub(crate) fn label(id: u32) -> LabelId {
    LabelId(id)
}

/// A function whose first `parameters` locals are its parameters. `locals` names the locals in
/// their order; a name that ends with `*` holds objects, one that ends with `^` a cell, the others numbers.
pub(crate) fn function(
    name: &str,
    parameters: u32,
    locals: &str,
    body: Vec<Statement>,
) -> Function {
    let locals = locals.split_whitespace().map(|name| Local {
        name: name.trim_end_matches(['*', '^']).to_owned(),
        class: if name.ends_with(['*', '^']) {
            Class::Object
        } else {
            Class::Number
        },
        site: None,
        holds: if name.ends_with('^') {
            Holds::Cell
        } else {
            Holds::Value
        },
    });
    Function {
        name: name.to_owned(),
        convention: Convention::Code,
        parameters: (0..parameters).map(LocalId).collect(),
        taken: Taken::NOTHING,
        further: Vec::new(),
        locals: locals.collect(),
        body: Block(body),
    }
}

/// A program with these functions, whose first one is `main`, and the static text `s0`.
pub(crate) fn program(functions: Vec<Function>) -> Program {
    Program {
        functions,
        statics: vec![Static::Text("hello".to_owned())],
        globals: 0,
        start: None,
        main: Some(FunctionId(0)),
        tests: Vec::new(),
        effects: Vec::new(),
        members: Vec::new(),
        sites: Vec::new(),
        names: None,
    }
}

/// `Let(local, value)`.
pub(crate) fn define(local: u32, value: Value) -> Statement {
    Statement::Let(l(local), value)
}

/// New text from the runtime library: two texts after each other.
pub(crate) fn join(left: u32, right: u32) -> Value {
    Value::Runtime(RuntimeFunction::TextJoin, vec![l(left), l(right)])
}

/// The static text `s0`.
pub(crate) fn static_text() -> Value {
    Value::Static(StaticId(0))
}

/// A call of function `id`.
pub(crate) fn call(id: u32, arguments: &[u32]) -> Value {
    Value::Call(
        FunctionId(id),
        arguments.iter().map(|id| l(*id)).collect(),
        Taken::NOTHING,
    )
}

/// `if condition { then } else { otherwise }`.
pub(crate) fn when(condition: u32, then: Vec<Statement>, otherwise: Vec<Statement>) -> Statement {
    Statement::If {
        condition: l(condition),
        then: Block(then),
        otherwise: Block(otherwise),
    }
}

/// A block that `Break` can leave.
pub(crate) fn labeled(id: u32, body: Vec<Statement>) -> Statement {
    Statement::Labeled(label(id), Block(body))
}

/// A loop.
pub(crate) fn repeat(id: u32, body: Vec<Statement>) -> Statement {
    Statement::Loop(label(id), Block(body))
}

/// `Break`.
pub(crate) fn leave(id: u32) -> Statement {
    Statement::Break(label(id))
}

/// `Continue`.
pub(crate) fn again(id: u32) -> Statement {
    Statement::Continue(label(id))
}

/// `Return`.
pub(crate) fn ret(local: u32) -> Statement {
    Statement::Return(l(local))
}

/// `Set`.
pub(crate) fn set(local: u32, value: u32) -> Statement {
    Statement::Set(l(local), l(value))
}

/// `Declare`.
pub(crate) fn declare(local: u32) -> Statement {
    Statement::Declare(l(local))
}

/// `Drop`.
pub(crate) fn release(local: u32) -> Statement {
    Statement::Drop(l(local))
}

/// `Dup`.
pub(crate) fn dup(local: u32) -> Statement {
    Statement::Dup(l(local))
}

/// Adds the counts, checks that the check of MIR finds nothing, and gives back the printed form
/// of function `id`.
pub(crate) fn counted(program: Program, id: usize) -> String {
    let lowered = asterion_mir_verify::verify(&program, Stage::Lowered, Cores::ONE);
    assert!(lowered.is_empty(), "{}", lines(&lowered));
    let program = asterion_mir_counts::add_counts(program, Cores::ONE);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    assert!(mistakes.is_empty(), "{}\n{program}", lines(&mistakes));
    program.functions.get(id).unwrap().to_string()
}

/// The mistakes, one on each line.
pub(crate) fn lines(mistakes: &[asterion_mir_verify::Mistake]) -> String {
    let lines: Vec<String> = mistakes.iter().map(ToString::to_string).collect();
    lines.join("\n")
}

/// Adds the counts, checks that the check of MIR finds nothing, and gives back function `id`.
pub(crate) fn released(program: Program, id: usize) -> Function {
    let program = asterion_mir_counts::add_counts(program, Cores::ONE);
    let mistakes = asterion_mir_verify::verify(&program, Stage::Counted, Cores::ONE);
    assert!(mistakes.is_empty(), "{}\n{program}", lines(&mistakes));
    program.functions.get(id).unwrap().clone()
}
