//! What the lowering of one function keeps track of.

use asterion_core::{Body, LoopId, Ty, VariableId};
use asterion_span::{ItemId, UnorderedMap};

use crate::lower::context::Context;
use crate::lower::effects::Exit;
use crate::lower::types::TypeScope;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Block, Class, LabelId, Local, LocalId, Statement, Value};

/// A value that lowered code computed: the local that holds it, and its type.
#[derive(Debug, Clone)]
pub(crate) struct Valued {
    /// The local.
    pub(crate) local: LocalId,
    /// Its type in Core.
    pub(crate) ty: Ty,
}

/// The lowering of one function.
pub(crate) struct Lowering<'context, 'core> {
    /// The whole program.
    pub(crate) context: &'context mut Context<'core>,
    /// The Core code of the function.
    pub(crate) body: &'core Body,
    /// The locals so far.
    pub(crate) locals: Vec<Local>,
    /// The blocks that are not finished, the innermost last.
    blocks: Vec<Vec<Statement>>,
    /// The local of each Core variable.
    variables: UnorderedMap<VariableId, LocalId>,
    /// The label of each Core loop.
    loops: UnorderedMap<usize, LabelId>,
    /// How many labels there are.
    labels: u32,
    /// The type parameters of the function.
    pub(crate) scope: TypeScope,
    /// The evidence that the function gets, in the order of its needs.
    pub(crate) evidence: Vec<LocalId>,
    /// The trait of each evidence.
    pub(crate) needs: Vec<ItemId>,
    /// The handlers of its effects, if it has any.
    pub(crate) handlers: Option<LocalId>,
    /// What the ways out of the current code pass, the innermost last (ARC-26).
    pub(crate) exits: Vec<Exit>,
}

impl<'context, 'core> Lowering<'context, 'core> {
    /// Starts to lower a function with this code.
    pub(crate) fn new(context: &'context mut Context<'core>, body: &'core Body) -> Self {
        Lowering {
            context,
            body,
            locals: Vec::new(),
            blocks: vec![Vec::new()],
            variables: UnorderedMap::default(),
            loops: UnorderedMap::default(),
            labels: 0,
            scope: TypeScope::default(),
            evidence: Vec::new(),
            needs: Vec::new(),
            handlers: None,
            exits: Vec::new(),
        }
    }

    /// A new local.
    pub(crate) fn local(&mut self, name: &str, class: Class) -> Lowered<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).map_err(|_| too_many())?);
        self.locals.push(Local {
            name: name.to_owned(),
            class,
        });
        Ok(id)
    }

    /// A new local for values of a type.
    pub(crate) fn local_of(&mut self, name: &str, ty: &Ty) -> Lowered<LocalId> {
        let class = self.context.class(ty, &self.scope)?;
        self.local(name, class)
    }

    /// Adds a statement to the innermost block.
    pub(crate) fn emit(&mut self, statement: Statement) {
        if let Some(block) = self.blocks.last_mut() {
            block.push(statement);
        }
    }

    /// A new local with a value.
    pub(crate) fn assign(&mut self, name: &str, ty: Ty, value: Value) -> Lowered<Valued> {
        let local = self.local_of(name, &ty)?;
        self.emit(Statement::Let(local, value));
        Ok(Valued { local, ty })
    }

    /// A new local with a number.
    pub(crate) fn number(&mut self, ty: Ty, bits: u64) -> Lowered<Valued> {
        self.assign("number", ty, Value::Number(bits))
    }

    /// The value `()`.
    pub(crate) fn unit(&mut self) -> Lowered<Valued> {
        self.number(Ty::Unit, 0)
    }

    /// Code after something that never ends normally: a local that nothing reads.
    pub(crate) fn never(&mut self) -> Lowered<Valued> {
        self.number(Ty::Never, 0)
    }

    /// Lowers a block of code with `lower`, and gives back the statements and what `lower` gave.
    pub(crate) fn block<T>(
        &mut self,
        lower: impl FnOnce(&mut Self) -> Lowered<T>,
    ) -> Lowered<(Block, T)> {
        self.blocks.push(Vec::new());
        let result = lower(self);
        let statements = self.blocks.pop().unwrap_or_default();
        Ok((Block(statements), result?))
    }

    /// A new label.
    pub(crate) fn label(&mut self) -> LabelId {
        self.labels += 1;
        LabelId(self.labels)
    }

    /// The label of a Core loop, which is new the first time.
    pub(crate) fn loop_label(&mut self, id: LoopId) -> LabelId {
        if let Some(label) = self.loops.get(&id.0) {
            return *label;
        }
        let label = self.label();
        self.loops.insert(id.0, label);
        label
    }

    /// Remembers the local of a Core variable.
    pub(crate) fn bind(&mut self, variable: VariableId, local: LocalId) {
        self.variables.insert(variable, local);
    }

    /// The local of a Core variable.
    pub(crate) fn variable(&self, variable: VariableId) -> Lowered<LocalId> {
        let found = self.variables.get(&variable).copied();
        found.ok_or(Problem::Broken("a variable is used before it exists"))
    }

    /// Whether a Core variable has a local already.
    pub(crate) fn has_variable(&self, variable: VariableId) -> bool {
        self.variables.get(&variable).is_some()
    }

    /// The statements of the function, once it is lowered.
    pub(crate) fn finish(mut self) -> (Block, Vec<Local>) {
        let statements = self.blocks.pop().unwrap_or_default();
        (Block(statements), self.locals)
    }
}

fn too_many() -> Problem {
    Problem::NotYet(Feature::LargeObject)
}
