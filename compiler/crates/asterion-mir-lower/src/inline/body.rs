use std::mem;

use asterion_mir::blocks;
use asterion_mir::{Block, Class, Function, FunctionId, LabelId, Local, LocalId, Program, SiteId};
use asterion_mir::{Statement, Value};
use asterion_span::{UnorderedMap, UnorderedSet};

use super::mapped::Mapped;
use crate::context::Sites;

/// How many statements a function may have and still be inlined.
const LIMIT: u32 = 48;

/// Inlines the small pure functions of a program.
#[must_use]
pub(crate) fn inline_program(
    mut program: Program,
    pure: &UnorderedSet<FunctionId>,
    mut sites: Sites,
) -> Program {
    let bodies = candidate_bodies(&program, pure);
    let functions = mem::take(&mut program.functions);
    program.functions = functions
        .into_iter()
        .map(|function| inline_in_function(function, &bodies, &mut sites))
        .collect();
    program.sites = sites.all;
    program
}

/// The body of a function that may be inlined, with its parameters.
struct Body {
    parameters: Vec<LocalId>,
    locals: Vec<Local>,
    code: Block,
}

/// The bodies of all functions that may be inlined.
fn candidate_bodies(
    program: &Program,
    pure: &UnorderedSet<FunctionId>,
) -> UnorderedMap<FunctionId, Body> {
    let mut bodies = UnorderedMap::default();
    for (position, function) in program.functions.iter().enumerate() {
        let Ok(number) = u32::try_from(position) else {
            continue;
        };
        let id = FunctionId(number);
        if pure.contains(&id) && is_inlineable(function, id, pure) {
            bodies.insert(
                id,
                Body {
                    parameters: function.parameters.clone(),
                    locals: function.locals.clone(),
                    code: function.body.clone(),
                },
            );
        }
    }
    bodies
}

/// Whether a function is pure, small, and has nothing that cannot be copied into a caller.
fn is_inlineable(function: &Function, id: FunctionId, pure: &UnorderedSet<FunctionId>) -> bool {
    if function.locals.len() > usize::try_from(LIMIT).unwrap_or(usize::MAX) {
        return false;
    }
    let mut scan = Scan {
        pure,
        self_id: id,
        statements: 0,
        allowed: true,
    };
    scan.block(&function.body);
    scan.allowed && scan.statements <= LIMIT
}

/// Looks through a body for calls to itself, effects, closures, and its size.
struct Scan<'pure> {
    pure: &'pure UnorderedSet<FunctionId>,
    self_id: FunctionId,
    statements: u32,
    allowed: bool,
}

impl Scan<'_> {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        if !self.allowed {
            return;
        }
        self.statements = self.statements.saturating_add(1);
        match statement {
            Statement::Let(_, value) => self.value(value),
            Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
            Statement::If {
                then, otherwise, ..
            } => {
                self.block(then);
                self.block(otherwise);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    self.block(case);
                }
            }
            Statement::Loop(_, body) | Statement::Labeled(_, body) => self.block(body),
            Statement::Stopped { .. } | Statement::Unwind { .. } | Statement::Panic(_) => {
                self.allowed = false;
            }
        }
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Call(function, _) => {
                if *function == self.self_id || !self.pure.contains(function) {
                    self.allowed = false;
                }
            }
            Value::CallClosure(..) | Value::Closure(..) | Value::Types(_) | Value::Token(..) => {
                self.allowed = false;
            }
            Value::Copy(_)
            | Value::Number(_)
            | Value::Static(_)
            | Value::Global(_)
            | Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::Runtime(..)
            | Value::New { .. }
            | Value::Reusable { .. }
            | Value::Array(_)
            | Value::Field(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..) => {}
        }
    }
}

/// Inlines the calls in one function.
fn inline_in_function(
    function: Function,
    bodies: &UnorderedMap<FunctionId, Body>,
    sites: &mut Sites,
) -> Function {
    let Function {
        name,
        convention,
        parameters,
        locals,
        body,
    } = function;
    let mut caller = Caller {
        locals,
        bodies,
        next_label: max_label(&body).saturating_add(1),
        sites,
    };
    let body = caller.block(body);
    Function {
        name,
        convention,
        parameters,
        locals: caller.locals,
        body,
    }
}

/// What replaces the tags and locals of one inlined body.
pub(super) struct Mapping {
    pub(super) locals: UnorderedMap<LocalId, LocalId>,
    pub(super) labels: UnorderedMap<LabelId, LabelId>,
    pub(super) result: LocalId,
    pub(super) exit: LabelId,
}

/// A call of a small pure function that is being inlined.
struct InlineCall<'body> {
    local: LocalId,
    function: FunctionId,
    body: &'body Body,
    arguments: &'body [LocalId],
}

/// A function while its calls are inlined.
pub(super) struct Caller<'bodies> {
    locals: Vec<Local>,
    bodies: &'bodies UnorderedMap<FunctionId, Body>,
    next_label: u32,
    sites: &'bodies mut Sites,
}

impl Caller<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        let mut left = statements.into_iter().peekable();
        while let Some(statement) = left.next() {
            // A check of the call has the way out for a panic in it (PRG-100).
            if matches!(left.peek(), Some(Statement::Stopped { .. })) {
                output.push(self.remap_statement(statement));
            } else {
                self.statement(statement, &mut output);
            }
        }
        Block(output)
    }

    fn statement(&mut self, statement: Statement, output: &mut Vec<Statement>) {
        if let Statement::Let(local, Value::Call(function, arguments)) = statement {
            if let Some(body) = self.bodies.get(&function) {
                let call = InlineCall {
                    local,
                    function,
                    body,
                    arguments: &arguments,
                };
                self.inline_call(&call, output);
                return;
            }
            let value = Value::Call(function, arguments);
            output.push(Statement::Let(local, value));
            return;
        }
        output.push(self.remap_statement(statement));
    }

    fn remap_statement(&mut self, statement: Statement) -> Statement {
        match statement {
            Statement::If {
                condition,
                then,
                otherwise,
            } => Statement::If {
                condition,
                then: self.block(then),
                otherwise: self.block(otherwise),
            },
            Statement::Switch { value, cases } => {
                let cases = cases.into_iter().map(|case| self.block(case)).collect();
                Statement::Switch { value, cases }
            }
            Statement::Loop(label, body) => Statement::Loop(label, self.block(body)),
            Statement::Labeled(label, body) => Statement::Labeled(label, self.block(body)),
            other @ (Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_)) => other,
        }
    }

    fn inline_call(&mut self, call: &InlineCall<'_>, output: &mut Vec<Statement>) {
        let InlineCall {
            local,
            function,
            body,
            arguments,
        } = *call;
        if body.parameters.len() != arguments.len() {
            let value = Value::Call(function, arguments.to_vec());
            output.push(Statement::Let(local, value));
            return;
        }
        let Some(mut mapping) = self.mapping(local, body, arguments) else {
            let value = Value::Call(function, arguments.to_vec());
            output.push(Statement::Let(local, value));
            return;
        };
        let exit = mapping.exit;
        let mut inner = Mapped {
            caller: self,
            mapping: &mut mapping,
            output: Vec::new(),
        };
        inner.block(&body.code);
        output.push(Statement::Declare(local));
        output.push(Statement::Labeled(exit, Block(inner.output)));
    }

    fn mapping(&mut self, result: LocalId, body: &Body, arguments: &[LocalId]) -> Option<Mapping> {
        let mut mapped = UnorderedMap::default();
        for (parameter, argument) in body.parameters.iter().zip(arguments) {
            let parameter_class = class_of(&body.locals, *parameter)?;
            let argument_class = class_of(&self.locals, *argument)?;
            if parameter_class != argument_class {
                return None;
            }
            mapped.insert(*parameter, *argument);
        }
        let outer = site_of(&self.locals, result);
        let base = self.locals.len();
        let mut count = 0usize;
        for (position, _) in body.locals.iter().enumerate() {
            let id = LocalId(u32::try_from(position).ok()?);
            if body.parameters.contains(&id) {
                continue;
            }
            let fresh = LocalId(u32::try_from(base + count).ok()?);
            mapped.insert(id, fresh);
            count += 1;
        }
        for (position, local) in body.locals.iter().enumerate() {
            let id = LocalId(u32::try_from(position).ok()?);
            if body.parameters.contains(&id) {
                continue;
            }
            let class = remap_class(&mapped, local.class);
            let site = self.sites.copied(local.site, outer);
            self.locals.push(Local {
                name: local.name.clone(),
                class,
                site,
            });
        }
        let exit = self.new_label()?;
        Some(Mapping {
            locals: mapped,
            labels: UnorderedMap::default(),
            result,
            exit,
        })
    }

    pub(super) fn new_label(&mut self) -> Option<LabelId> {
        let id = LabelId(self.next_label);
        self.next_label = self.next_label.checked_add(1)?;
        Some(id)
    }
}

/// The class of a local of a function.
fn class_of(locals: &[Local], local: LocalId) -> Option<Class> {
    let position = usize::try_from(local.0).ok()?;
    locals.get(position).map(|found| found.class)
}

/// Where the code of a local is.
fn site_of(locals: &[Local], local: LocalId) -> Option<SiteId> {
    let position = usize::try_from(local.0).ok()?;
    locals.get(position).and_then(|found| found.site)
}

/// The class of a local with the types local of an inlined body mapped into the caller.
pub(super) fn remap_class(mapped: &UnorderedMap<LocalId, LocalId>, class: Class) -> Class {
    match class {
        Class::Number => Class::Number,
        Class::Object => Class::Object,
        Class::Unknown { types, bit } => Class::Unknown {
            types: mapped.get(&types).copied().unwrap_or(types),
            bit,
        },
    }
}

/// The largest label number in a block.
fn max_label(block: &Block) -> u32 {
    let mut largest = 0;
    for statement in &block.0 {
        match statement {
            Statement::Loop(label, _)
            | Statement::Labeled(label, _)
            | Statement::Break(label)
            | Statement::Continue(label) => largest = largest.max(label.0),
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Return(_)
            | Statement::Stopped { .. }
            | Statement::Unwind { .. }
            | Statement::Panic(_)
            | Statement::Dup(_)
            | Statement::Drop(_)
            | Statement::If { .. }
            | Statement::Switch { .. } => {}
        }
        for inner in blocks::inner_blocks(statement) {
            largest = largest.max(max_label(inner));
        }
    }
    largest
}
