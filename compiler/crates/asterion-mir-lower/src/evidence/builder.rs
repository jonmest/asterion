//! Code in a function or outside of one, which makes evidence.

use crate::code::function::Lowering;
use crate::context::Context;
use crate::evidence::objects;
use crate::problem::Lowered;
use asterion_mir::Value;
use asterion_mir::{Block, Class, Convention, Function, FunctionId, Local, LocalId, Statement};
use asterion_mir::{Holds, Taken};

/// What adds locals and statements to a function: the lowering of Core code, or [`Code`].
pub(crate) trait Builder<'core> {
    /// The whole program.
    fn context(&mut self) -> &mut Context<'core>;
    /// A new local.
    fn add_local(&mut self, name: &str, class: Class) -> Lowered<LocalId>;
    /// Adds a statement.
    fn add(&mut self, statement: Statement);

    /// A new local with a value.
    fn let_local(&mut self, name: &str, class: Class, value: Value) -> Lowered<LocalId> {
        let local = self.add_local(name, class)?;
        self.add(Statement::Let(local, value));
        Ok(local)
    }
}

impl<'core> Builder<'core> for Lowering<'_, 'core> {
    fn context(&mut self) -> &mut Context<'core> {
        self.context
    }

    fn add_local(&mut self, name: &str, class: Class) -> Lowered<LocalId> {
        self.local(name, class)
    }

    fn add(&mut self, statement: Statement) {
        self.emit(statement);
    }
}

/// A function that is not lowered from Core: its locals and statements.
pub(crate) struct Code<'context, 'core> {
    context: &'context mut Context<'core>,
    locals: Vec<Local>,
    statements: Vec<Statement>,
}

impl<'core> Builder<'core> for Code<'_, 'core> {
    fn context(&mut self) -> &mut Context<'core> {
        self.context
    }

    fn add_local(&mut self, name: &str, class: Class) -> Lowered<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).map_err(|_| objects::many())?);
        self.locals.push(Local {
            name: name.to_owned(),
            class,
            site: None,
            holds: Holds::Value,
        });
        Ok(id)
    }

    fn add(&mut self, statement: Statement) {
        self.statements.push(statement);
    }
}

impl<'context, 'core> Code<'context, 'core> {
    /// An empty function.
    pub(crate) fn new(context: &'context mut Context<'core>) -> Self {
        Code {
            context,
            locals: Vec::new(),
            statements: Vec::new(),
        }
    }

    /// Defines the function `id` with these parameters and the code so far.
    pub(crate) fn define(
        self,
        id: FunctionId,
        name: String,
        parameters: Vec<LocalId>,
    ) -> Lowered<()> {
        self.context.define(
            id,
            Function {
                name,
                convention: Convention::Code,
                parameters,
                taken: Taken::NOTHING,
                locals: self.locals,
                body: Block(self.statements),
            },
        )
    }
}
