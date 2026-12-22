//! Lowers a whole program: its functions, the values outside of functions, `main`, and the tests.

use asterion_abi::RuntimeFunction;
use asterion_core::{Body, Function as CoreFunction, Program as CoreProgram, Test as CoreTest, Ty};
use asterion_span::{FileId, UnorderedSet};

use crate::code::function::Lowering;
use crate::code::names::{self, Naming, Paths};
use crate::code::rounds::{self, Inputs};
use crate::context::Context;
use crate::effects::{self, Written};
use crate::inline;
use crate::problem::{Lowered, Problem};
use crate::types::{self, TypeScope};
use asterion_mir::Value;
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, GlobalId, Local, LocalId, Program, Statement,
    Test,
};

/// Lowers a program whose files are all outside the standard library.
///
/// # Errors
/// If the program uses something that the native target cannot compile yet, or if Core is not as
/// the compiler should have made it.
pub fn lower(core: &CoreProgram) -> Result<Program, Problem> {
    lower_with_standard(core, &UnorderedSet::default())
}

/// Lowers a program, knowing which files are those of the standard library.
///
/// # Errors
/// If the program uses something that the native target cannot compile yet, or if Core is not as
/// the compiler should have made it.
pub fn lower_with_standard(
    core: &CoreProgram,
    standard: &UnorderedSet<FileId>,
) -> Result<Program, Problem> {
    lower_in(Context::new(core, standard)?, standard, |_| None)
}

/// Lowers a program for a debugger: it knows its variables and their types, each variable keeps its
/// value until its block ends, and no function is copied into another one.
///
/// # Errors
/// As those of `lower_with_standard`.
pub fn lower_for_debugger(
    core: &CoreProgram,
    standard: &UnorderedSet<FileId>,
    paths: Paths<'_>,
) -> Result<Program, Problem> {
    let mut context = Context::new(core, standard)?;
    context.naming = Some(Naming::new(paths.folder));
    lower_in(context, standard, paths.of)
}

fn lower_in(
    mut context: Context<'_>,
    standard: &UnorderedSet<FileId>,
    path_of: impl Fn(FileId) -> Option<String>,
) -> Result<Program, Problem> {
    let core = context.core;
    for function in &core.functions {
        if let Some(naming) = &mut context.naming {
            naming.path = path_of(function.id.file).unwrap_or_default();
        }
        lower_function(&mut context, function)?;
    }
    let start = start(&mut context)?;
    let main = match &core.main {
        Some(main) => {
            let main_code = context
                .code(main.function)
                .ok_or(Problem::Broken("no main"))?;
            let target = context.function(main.function)?;
            let result = context.signature(main.function)?.result.clone();
            let called = Called {
                target,
                body: &main_code.body,
                written: Written::Main(&main.failures),
            };
            Some(entry(&mut context, called, &result)?)
        }
        None => None,
    };
    let mut tests = Vec::new();
    for test in &core.tests {
        tests.push(lower_test(&mut context, test)?);
    }
    if context.is_profiled {
        // A program that makes no objects itself has such a place as well (`Program::is_profiled`).
        context.sites.making("object", None);
    }
    if context.naming.is_some() {
        names::add_functions(&mut context)?;
    }
    let pure = pure_functions(&context, core, standard)?;
    let mut functions = Vec::new();
    for function in context.output {
        functions.push(function.ok_or(Problem::Broken("a function was not lowered"))?);
    }
    let program = Program {
        functions,
        statics: context.statics,
        globals: u32::try_from(core.values.len()).map_err(|_| Problem::Broken("many values"))?,
        start: Some(start),
        main,
        tests,
        sites: Vec::new(),
        names: context.naming.map(Naming::finish),
    };
    if program.names.is_some() {
        return Ok(Program {
            sites: context.sites.all,
            ..program
        });
    }
    Ok(inline::inline_program(program, &pure, context.sites))
}

/// The functions of the program that have no effects, which the inliner may copy into callers.
fn pure_functions<'core>(
    context: &Context<'core>,
    core: &'core CoreProgram,
    standard: &UnorderedSet<FileId>,
) -> Lowered<UnorderedSet<FunctionId>> {
    let mut pure = UnorderedSet::default();
    if standard.is_empty() {
        return Ok(pure);
    }
    for function in &core.functions {
        if types::effects_of(&function.body.effects)?.is_empty() {
            pure.insert(context.function(function.id)?);
        }
    }
    Ok(pure)
}

/// Lowers a function of Core into the place that the context reserved for it.
fn lower_function<'core>(
    context: &mut Context<'core>,
    function: &'core CoreFunction,
) -> Lowered<()> {
    let id = context.function(function.id)?;
    let allowed = !context.is_trait_member(function.id);
    let mut lowering = Lowering::new(context, &function.body);
    lowering.direct_row_allowed = allowed;
    lowering.start = function.body.places.start();
    let parameters = rounds::lower_code(&mut lowering, function)?;
    lowering.finish(id, function.name.clone(), parameters)
}

/// A test: its code as a function, and a function that the runtime library calls.
fn lower_test<'core>(context: &mut Context<'core>, test: &'core CoreTest) -> Lowered<Test> {
    if let (Some(naming), Some(start)) = (&mut context.naming, test.body.places.start()) {
        // Only the program itself has tests, so the path in its package is that from its folder.
        naming.path = start.file;
    }
    let id = context.reserve()?;
    let mut lowering = Lowering::new(context, &test.body);
    lowering.start = test.body.places.start();
    let mut inputs = Inputs::default();
    lowering.lower_once(&mut inputs)?;
    lowering.finish(id, format!("test {}", test.name), inputs.all)?;
    let called = Called {
        target: id,
        body: &test.body,
        written: Written::Test(&test.failures),
    };
    let function = entry(context, called, &Ty::Unit)?;
    Ok(Test {
        module: context.text(&test.module)?,
        name: context.text(&test.name)?,
        function,
    })
}

/// The function that an entry calls.
#[derive(Clone, Copy)]
struct Called<'core> {
    /// The function.
    target: FunctionId,
    /// Its code in Core.
    body: &'core Body,
    /// How the failures that end it are written.
    written: Written<'core>,
}

/// A function that the runtime library calls, which calls a function with the handlers of the
/// system, and gives back the stop signal zero, or the text of a failure with the signal of
/// failures.
fn entry<'core>(
    context: &mut Context<'core>,
    called: Called<'core>,
    result: &Ty,
) -> Lowered<FunctionId> {
    let Called {
        target,
        body,
        written,
    } = called;
    let id = context.reserve()?;
    let class = context.class(result, &TypeScope::default())?;
    let locals = vec![
        local("handlers", Class::Number),
        local("result", class),
        local("signal", Class::Number),
        local("stopped", Class::Number),
        local("stop signal", Class::Number),
    ];
    let mut statements = Vec::new();
    let mut arguments = Vec::new();
    let has_effects = !types::effects_of(&body.effects)?.is_empty();
    if has_effects {
        let handlers = context.system_handlers(body, written)?;
        statements.push(Statement::Let(LocalId(0), Value::Static(handlers)));
        arguments.push(LocalId(0));
    }
    statements.push(Statement::Let(LocalId(1), Value::Call(target, arguments)));
    if has_effects {
        statements.push(effects::passed_on(LocalId(3), LocalId(4)));
    }
    statements.push(Statement::Let(LocalId(2), Value::Number(0)));
    statements.push(Statement::Return(LocalId(1)));
    context.define(
        id,
        Function {
            name: "entry".to_owned(),
            convention: Convention::Entry,
            parameters: Vec::new(),
            locals,
            body: Block(statements),
        },
    )?;
    Ok(id)
}

/// The function that computes the values outside of functions, in their order, and makes them
/// static.
fn start(context: &mut Context<'_>) -> Lowered<FunctionId> {
    let id = context.reserve()?;
    let mut locals = Vec::new();
    let mut statements = Vec::new();
    let core = context.core;
    for (position, value) in core.values.iter().enumerate() {
        let function = context.function(*value)?;
        let ty = context.signature(*value)?.result.clone();
        let class = context.class(&ty, &TypeScope::default())?;
        let computed = LocalId(u32::try_from(locals.len()).map_err(|_| Problem::Broken("many"))?);
        locals.push(local("value", class));
        statements.push(Statement::Let(computed, Value::Call(function, Vec::new())));
        if class.is_counted() {
            let done = LocalId(u32::try_from(locals.len()).map_err(|_| Problem::Broken("many"))?);
            locals.push(local("static", Class::Number));
            let runtime = Value::Runtime(RuntimeFunction::MakeStatic, vec![computed]);
            statements.push(Statement::Let(done, runtime));
        }
        let global = GlobalId(u32::try_from(position).map_err(|_| Problem::Broken("many"))?);
        statements.push(Statement::SetGlobal(global, computed));
    }
    let signal = LocalId(u32::try_from(locals.len()).map_err(|_| Problem::Broken("many"))?);
    locals.push(local("signal", Class::Number));
    statements.push(Statement::Let(signal, Value::Number(0)));
    statements.push(Statement::Return(signal));
    context.define(
        id,
        Function {
            name: "start".to_owned(),
            convention: Convention::Entry,
            parameters: Vec::new(),
            locals,
            body: Block(statements),
        },
    )?;
    Ok(id)
}

fn local(name: &str, class: Class) -> Local {
    Local {
        name: name.to_owned(),
        class,
        site: None,
    }
}
