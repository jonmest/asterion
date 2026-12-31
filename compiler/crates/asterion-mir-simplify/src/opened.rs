//! Passes the fields of an object in its place, where a function only reads them.
//!
//! A caller that makes an object, or a closure, only so that another function opens it does not need the object. If the
//! function reads fields of a parameter and does nothing else with it, its callers read them, and pass what they find.
//! The one that made the object knows them, and then the object is never made.
//!
//! # When this is right
//!
//! - All calls name the function. Nobody has its address, and the runtime library does not call it.
//! - The function reads the fields before anything else can happen. So the object has them, whichever variant it is, and
//!   its callers can read them just as well. An object never changes. A cell does, so it stays.
//!
//! It is only worth it if some caller makes the object right there. Otherwise the reads just move.

use std::collections::BTreeSet;
use std::mem;

use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Holds, Local, LocalId, Program, Statement,
    Static, StaticField, Value, blocks, change, ownership,
};
use asterion_span::Cores;

use crate::order;
use crate::uses::Uses;

/// How many fields can come in the place of an object: as many words as a call passes in registers.
const FIELDS: usize = 6;

/// A field that a function reads of a parameter.
struct Field {
    number: u32,
    /// The local that gets it in the function.
    local: Local,
    /// Where the word comes from that says whether the field is an object, if there is one.
    types: Option<Word>,
}

/// Where a function has a word with the bits of types.
#[derive(Clone, Copy)]
enum Word {
    /// In a parameter.
    Parameter(usize),
    /// In a field that it read before, at this position among those of the object.
    Field(usize),
}

/// For each parameter of a function, the fields that come in its place, or `None` if it stays.
type Opened = Vec<Option<Vec<Field>>>;

/// Changes the functions and their calls. Says of each function whether it changed.
pub(crate) fn open(program: &mut Program, cores: Cores) -> Vec<bool> {
    /// How many functions a processor takes at once.
    const TOGETHER: usize = 64;
    let parts = program.functions.chunks(TOGETHER).collect();
    let calls = cores.map(parts, |part: &[Function]| {
        part.iter().map(Calls::of).collect::<Vec<Calls>>()
    });
    let calls: Vec<Calls> = calls.into_iter().flatten().collect();
    let made = made_for(program, &calls);
    let opened: Vec<Option<Opened>> = (program.functions.iter_mut().zip(made))
        .map(|(function, made)| open_function(function, &made))
        .collect();
    let is_opened = |function: &FunctionId| {
        let opened = order::position(*function).and_then(|function| opened.get(function));
        opened.is_some_and(Option::is_some)
    };
    let functions = program.functions.iter_mut().zip(&calls).zip(&opened);
    let changed = functions.map(|((function, calls), own)| {
        let is_caller = calls.called.iter().any(is_opened);
        if is_caller {
            let body = mem::take(&mut function.body);
            let mut change = Change {
                opened: &opened,
                locals: &mut function.locals,
            };
            function.body = change.block(body);
        }
        is_caller || own.is_some()
    });
    changed.collect()
}

/// What a function calls and makes closures of.
struct Calls {
    called: Vec<FunctionId>,
    /// The parameters of others for which it makes the object right there.
    made: Vec<(FunctionId, usize)>,
    closures: Vec<FunctionId>,
}

impl Calls {
    fn of(function: &Function) -> Self {
        let values = blocks::values_given(&function.body);
        let is_new = |value: &Value| matches!(value, Value::New { .. } | Value::Closure(..));
        let new = values.iter().filter(|(_, value)| is_new(value));
        let mut new: Vec<LocalId> = new.map(|(local, _)| *local).collect();
        new.sort_unstable();
        let mut calls = Self {
            called: Vec::new(),
            made: Vec::new(),
            closures: Vec::new(),
        };
        for (_, value) in values {
            if let Value::Closure(function, _) = value {
                calls.closures.push(*function);
            } else if let Value::Call(called, arguments, _) = value {
                calls.called.push(*called);
                let arguments = arguments.iter().enumerate();
                let arguments =
                    arguments.filter(|(_, argument)| new.binary_search(argument).is_ok());
                calls.made.extend(arguments.map(|(at, _)| (*called, at)));
            }
        }
        calls
    }
}

/// For each function, the parameters for which some caller makes the object right there. None for a function whose
/// address somebody has.
fn made_for(program: &Program, calls: &[Calls]) -> Vec<BTreeSet<usize>> {
    let mut made = vec![BTreeSet::new(); program.functions.len()];
    let objects = calls.iter().flat_map(|calls| &calls.made);
    for (called, at) in objects {
        if let Some(made) = order::position(*called).and_then(|called| made.get_mut(called)) {
            made.insert(*at);
        }
    }
    let statics = program.statics.iter().filter_map(|object| match object {
        Static::Object { fields, .. } => Some(fields),
        Static::Text(_) => None,
    });
    let statics = statics.flatten().filter_map(|field| match field {
        StaticField::Code(function) => Some(*function),
        StaticField::Static(_) | StaticField::Number(_) => None,
    });
    let closures = calls
        .iter()
        .flat_map(|calls| calls.closures.iter().copied());
    let started = program.start.iter().chain(&program.main).copied();
    let tests = program.tests.iter().map(|test| test.function);
    for function in statics.chain(closures).chain(started).chain(tests) {
        if let Some(made) = order::position(function).and_then(|function| made.get_mut(function)) {
            made.clear();
        }
    }
    made
}

/// Gives a function the fields of its parameters `made`, where it can.
fn open_function(function: &mut Function, made: &BTreeSet<usize>) -> Option<Opened> {
    if made.is_empty() || function.convention != Convention::Code {
        return None;
    }
    let uses = Uses::of(function);
    let mut parameters = Vec::new();
    let mut opened = Opened::new();
    for (at, parameter) in function.parameters.iter().enumerate() {
        let read = Some(*parameter).filter(|_| made.contains(&at));
        let read = read.and_then(|parameter| read_first(function, &uses, parameter));
        if let Some(Read { names, fields }) = read {
            parameters.extend(names);
            opened.push(Some(fields));
        } else {
            parameters.push(*parameter);
            opened.push(None);
        }
    }
    if opened.iter().all(Option::is_none) {
        return None;
    }
    let is_opened = |local: &LocalId| {
        let mut all = function.parameters.iter().zip(&opened);
        all.any(|(parameter, fields)| parameter == local && fields.is_some())
    };
    let Block(statements) = &mut function.body;
    statements.retain(|statement| {
        !matches!(statement, Statement::Let(_, Value::Field(object, _)) if is_opened(object))
    });
    function.parameters = parameters;
    Some(opened)
}

/// The fields that a function reads of a parameter, with the locals that get them.
struct Read {
    names: Vec<LocalId>,
    fields: Vec<Field>,
}

/// What a function reads of a parameter at its start, if it does nothing else with it.
fn read_first(function: &Function, uses: &Uses, parameter: LocalId) -> Option<Read> {
    let own = local_of(function, parameter)?;
    if own.class != Class::Object || own.holds != Holds::Value {
        return None;
    }
    let mut left = uses.of_local(parameter).reads;
    let mut read = Read {
        names: Vec::new(),
        fields: Vec::new(),
    };
    let Block(statements) = &function.body;
    let first = statements.iter().take_while(|statement| {
        // Reading an object, and what only calculates, cannot end the function.
        matches!(statement, Statement::Let(_, value) if ownership::is_pure(value))
    });
    for statement in first {
        let Statement::Let(local, Value::Field(object, number)) = statement else {
            continue;
        };
        if *object != parameter {
            continue;
        }
        left = left.checked_sub(1)?;
        if uses.of_local(*local).reads == 0 && !gives_types(function, *local) {
            continue;
        }
        let found = local_of(function, *local)?;
        let types = match found.class {
            Class::Number | Class::Object => None,
            Class::Unknown { types, .. } => Some(word(function, &read.names, types)?),
        };
        read.names.push(*local);
        read.fields.push(Field {
            number: *number,
            local: found.clone(),
            types,
        });
    }
    (left == 0 && read.fields.len() <= FIELDS).then_some(read)
}

fn word(function: &Function, read: &[LocalId], types: LocalId) -> Option<Word> {
    if let Some(at) = read.iter().position(|name| *name == types) {
        return Some(Word::Field(at));
    }
    let mut parameters = function.parameters.iter();
    parameters
        .position(|name| *name == types)
        .map(Word::Parameter)
}

/// Whether a local has the word that says which types of other locals are objects.
fn gives_types(function: &Function, local: LocalId) -> bool {
    let mut locals = function.locals.iter();
    locals.any(|other| matches!(other.class, Class::Unknown { types, .. } if types == local))
}

fn local_of(function: &Function, LocalId(local): LocalId) -> Option<&Local> {
    function.locals.get(usize::try_from(local).ok()?)
}

/// Changes the calls in a function.
struct Change<'function> {
    opened: &'function [Option<Opened>],
    locals: &'function mut Vec<Local>,
}

impl Change<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        for mut statement in statements {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if let Statement::Let(_, Value::Call(called, arguments, _)) = &mut statement
                && let Some(Some(opened)) =
                    order::position(*called).and_then(|at| self.opened.get(at))
            {
                *arguments = self.arguments(arguments, opened, &mut output);
            }
            output.push(statement);
        }
        Block(output)
    }

    /// The arguments with the fields of objects in their place, which `output` reads.
    fn arguments(
        &mut self,
        arguments: &[LocalId],
        opened: &Opened,
        output: &mut Vec<Statement>,
    ) -> Vec<LocalId> {
        let mut all = Vec::new();
        for (argument, fields) in arguments.iter().zip(opened) {
            let Some(fields) = fields else {
                all.push(*argument);
                continue;
            };
            let mut read: Vec<LocalId> = Vec::new();
            for field in fields {
                let mut local = field.local.clone();
                let given = field.types.and_then(|types| match types {
                    Word::Parameter(at) => arguments.get(at),
                    Word::Field(at) => read.get(at),
                });
                if let (Class::Unknown { types, .. }, Some(given)) = (&mut local.class, given) {
                    *types = *given;
                }
                let name = LocalId(u32::try_from(self.locals.len()).unwrap_or(u32::MAX));
                self.locals.push(local);
                output.push(Statement::Let(name, Value::Field(*argument, field.number)));
                read.push(name);
            }
            all.append(&mut read);
        }
        all
    }
}
