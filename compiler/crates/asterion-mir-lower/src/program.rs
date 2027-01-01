//! Lowers a whole program: its functions, the values outside of functions, `main`, and the tests.

use asterion_abi::RuntimeFunction;
use asterion_core::{
    Body, BuiltIn, Expr, Function as CoreFunction, Program as CoreProgram, RunOperation,
    Test as CoreTest, Ty,
};
use asterion_mir::ends::Panics;
use asterion_mir::{Holds, Taken};
use asterion_span::{FileId, ItemId, UnorderedSet};

use crate::code::function::Lowering;
use crate::code::names::{self, Naming, Paths};
use crate::code::rounds::{self, Inputs};
use crate::context::Context;
use crate::effects::{self, Written};
use crate::evidence::builder::{Builder, Code};
use crate::problem::{Lowered, Problem};
use crate::type_words::layout::Layout;
use crate::type_words::limits;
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
    let mut disabled = UnorderedSet::default();
    loop {
        let context = Context::with_disabled(core, standard, disabled.clone())?;
        match lower_in(context, |_| None) {
            Err(Problem::DisabledFlat(key)) => {
                if !disabled.insert(*key) {
                    return Err(Problem::Broken("a flat type was turned off twice"));
                }
            }
            other => return other,
        }
    }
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
    let mut disabled = UnorderedSet::default();
    loop {
        let mut context = Context::with_disabled(core, standard, disabled.clone())?;
        context.naming = Some(Naming::new(paths.folder));
        match lower_in(context, paths.of) {
            Err(Problem::DisabledFlat(key)) => {
                if !disabled.insert(*key) {
                    return Err(Problem::Broken("a flat type was turned off twice"));
                }
            }
            other => return other,
        }
    }
}

fn lower_in(
    mut context: Context<'_>,
    path_of: impl Fn(FileId) -> Option<String>,
) -> Result<Program, Problem> {
    let core = context.core;
    for function in &core.functions {
        if let Some(naming) = &mut context.naming {
            naming.path = path_of(function.id.file).unwrap_or_default();
        }
        let id = context.function(function.id)?;
        lower_function(&mut context, function, id, None)?;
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
                item: Some(main.function),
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
    lower_copies(&mut context)?;
    let mut functions = Vec::new();
    for function in context.output {
        functions.push(function.ok_or(Problem::Broken("a function was not lowered"))?);
    }
    limits::check_words(&functions)?;
    let program = Program {
        functions,
        statics: context.statics,
        globals: u32::try_from(core.values.len()).map_err(|_| Problem::Broken("many values"))?,
        start: Some(start),
        main,
        tests,
        effects: context.handled.all,
        members: context.handled.of_traits,
        sites: context.sites.all,
        names: context.naming.map(Naming::finish),
    };
    Ok(program)
}

/// Lowers the copies of generic functions for known shapes that the calls asked for.
fn lower_copies(context: &mut Context<'_>) -> Lowered<()> {
    while let Some(waiting) = context.next_waiting() {
        let function = context
            .code(waiting.item)
            .ok_or(Problem::Broken("a function to copy does not exist"))?;
        lower_function(context, function, waiting.id, Some(waiting.shape))?;
    }
    Ok(())
}

/// Lowers a function of Core into the place that the context reserved for it, or into the place of
/// its copy for the classes of its type parameters.
fn lower_function<'core>(
    context: &mut Context<'core>,
    function: &'core CoreFunction,
    id: FunctionId,
    shape: Option<Box<[Layout]>>,
) -> Lowered<()> {
    limits::check_types(&function.name, function.type_parameters.len())?;
    let allowed = !context.is_trait_member(function.id);
    let result = context.signature(function.id)?.result.clone();
    let mut lowering = Lowering::new(context, &function.body);
    lowering.direct_row_allowed = allowed;
    lowering.start = function.body.places.start();
    lowering.shape = shape;
    lowering.gives = Some(result);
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
        item: None,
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
    /// What it is in Core, or `None` for a test, which looks up its handlers itself.
    item: Option<ItemId>,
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
        item,
        body,
        written,
    } = called;
    let id = context.reserve()?;
    let class = context.class(result, &TypeScope::default())?;
    let has_effects = !types::effects_of(&body.effects)?.is_empty();
    let mut code = Code::new(context);
    let mut arguments = Vec::new();
    if has_effects {
        let handlers = code.context().system_handlers(body, written)?;
        let handlers = code.let_local("handlers", Class::Number, Value::Static(handlers))?;
        arguments.push(handlers);
        let effects = item.map(|item| code.context().direct.of(item).to_vec());
        for effect in effects.unwrap_or_default() {
            let key = code.context().effect_key(&effect)?;
            let key = code.let_local("key", Class::Number, Value::Static(key))?;
            arguments.push(effects::look_up(&mut code, &effect, handlers, key)?);
        }
    }
    let called = Value::Call(target, arguments, Taken::NOTHING);
    let result = code.let_local("result", class, called)?;
    if has_effects {
        let value = code.add_local("stopped", Class::Number)?;
        let signal = code.add_local("stop signal", Class::Number)?;
        code.add(effects::passed_on(value, signal));
    }
    code.let_local("signal", Class::Number, Value::Number(0))?;
    code.add(Statement::Return(result));
    code.define_as(Convention::Entry, id, "entry".to_owned(), Vec::new())?;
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
        statements.push(Statement::Let(
            computed,
            Value::Call(function, Vec::new(), Taken::NOTHING),
        ));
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
            taken: Taken::NOTHING,
            further: Vec::new(),
            locals,
            body: Block(statements),
        },
    )?;
    Ok(id)
}

/// Whether the program can make a profile: whether code that it reaches performs `cpu_profile`
/// or `memory_profile` of `Inspect` (PRG-56, PRG-57).
pub(crate) fn is_profiled(core: &CoreProgram, standard: &UnorderedSet<FileId>) -> bool {
    let bodies = core.functions.iter().map(|function| &function.body);
    let mut all = bodies.chain(core.tests.iter().map(|test| &test.body));
    all.any(|body| {
        body.expressions.iter().any(|(_, expr)| {
            let Expr::Perform {
                operation, effects, ..
            } = expr
            else {
                return false;
            };
            let is_inspect = |effect: &Ty| {
                matches!(effect, Ty::Effect { id, name, .. }
                    if name == "Inspect" && standard.contains(&id.file))
            };
            ["cpu_profile", "memory_profile"].contains(&operation.as_str())
                && effects.row.parts().any(is_inspect)
        })
    })
}

/// What a panic can end besides the program, as far as the lowering cares: the request of a web
/// server or a call of gRPC, if the program answers some. A test is left as every test is.
pub(crate) fn panics(core: &CoreProgram) -> Panics {
    let calls = |expression: &Expr| {
        matches!(
            expression,
            Expr::BuiltIn {
                function: BuiltIn::Run(
                    RunOperation::HttpCallHandler | RunOperation::GrpcCallHandler
                ),
                ..
            }
        )
    };
    let mut bodies = core.functions.iter().map(|function| &function.body);
    let answers = bodies.any(|body| {
        body.expressions
            .iter()
            .any(|(_, expression)| calls(expression))
    });
    if answers && core.tests.is_empty() {
        Panics::EndRequest
    } else {
        Panics::EndProgram
    }
}

fn local(name: &str, class: Class) -> Local {
    Local {
        name: name.to_owned(),
        class,
        site: None,
        holds: Holds::Value,
    }
}
