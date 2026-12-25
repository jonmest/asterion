//! What the lowering of one function keeps track of.

use std::mem;
use std::rc::Rc;

use asterion_core::{Body, ExprId, LoopId, Place, Ty, VariableId};
use asterion_span::{ItemId, UnorderedMap};

use crate::code::names::Bound;
use crate::code::rounds::Rounds;
use crate::context::Context;
use crate::effects::{self, Exit, Left, Resumed};
use crate::problem::{Feature, Lowered, Problem};
use crate::types::TypeScope;
use asterion_mir::Value;
use asterion_mir::{Block, Class, Convention, Function, FunctionId, LabelId, Local, LocalId};
use asterion_mir::{SiteId, Statement, StaticId};

/// Whether a chain of handlers has a mark of the function's own row variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HandlersMark {
    /// No mark of the function is in the chain.
    Plain,
    /// The function put its own row variable's handlers at the front of the chain.
    Marked,
}

/// The row variable whose handlers a function keeps as they are, and their local.
#[derive(Debug, Clone)]
pub(crate) struct DirectRow {
    pub(crate) parameter: String,
    pub(crate) local: LocalId,
}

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
    /// The place that a variable stands for, which has no local (`places.rs`).
    pub(crate) places: UnorderedMap<VariableId, ExprId>,
    /// The label of each Core loop.
    pub(crate) loops: UnorderedMap<usize, LabelId>,
    /// Blocks whose end is where a `continue` of a loop goes, instead of its header.
    continue_blocks: Vec<(LoopId, LabelId)>,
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
    /// In a request: what the ways out pass at a value whose panic nothing checks yet.
    pub(crate) unchecked: Option<Vec<Exit>>,
    /// What went wrong while a check was added, which `finish` gives back.
    pub(crate) problem: Option<Problem>,
    /// The variables that can change and that clauses share, which live in cells.
    pub(crate) cells: Rc<[VariableId]>,
    /// In a clause that can go on after `resume`: the fiber of its `handle` (EFF-12).
    pub(crate) resumed: Option<Resumed>,
    /// In the code of a `handle` on a fiber: the ways out of it into the function around it, with
    /// the stop signals that take them.
    pub(crate) leaving: Vec<Left>,
    /// In a clause of a `handle` that tasks may share: its turn (EFF-33).
    pub(crate) turn: Option<LocalId>,
    /// The statements that look up the handlers of row variables, placed once before the body.
    prologue: Vec<Statement>,
    /// How many statements of the outer block come before the prologue.
    prologue_at: usize,
    /// The handlers looked up for each row variable, once for each object of handlers.
    row_handlers: Vec<FoundHandlers>,
    /// The empty object of handlers, once it is in the prologue.
    empty_handlers: Option<LocalId>,
    /// How many locals exist before the prologue, so their values are known there.
    ready: usize,
    /// The closure of each function of a trait, looked up once in each object of evidence.
    members: Vec<FoundMember>,
    /// For a function whose effects are only one row variable: that variable and the local with
    /// its handlers, which is the handlers parameter itself.
    pub(crate) direct_row: Option<DirectRow>,
    /// Whether the function may keep the handlers of a lone row variable directly.
    pub(crate) direct_row_allowed: bool,
    /// Whether the current chain of handlers has a mark of this function's own row variable.
    pub(crate) marked_handlers: HandlersMark,
    /// For a function that ends by calling itself: the loop that its code is in (EXP-30).
    pub(crate) rounds: Option<Rounds>,
    /// Where the expression that is being lowered is, for the calls that a panic lists (MODE-42).
    pub(crate) at: Option<SiteId>,
    /// Where the function starts, if it is code of the program.
    pub(crate) start: Option<Place>,
    /// The type of what the function gives back, once its code is lowered.
    pub(crate) gives: Option<Ty>,
    /// The variables that a debugger shows.
    pub(crate) bound: Vec<Bound>,
}

/// The closure of a function of a trait in an object of evidence.
struct FoundMember {
    /// The object of evidence.
    evidence: LocalId,
    /// The position of the closure in it.
    position: u32,
    /// The local that holds the closure.
    local: LocalId,
}

/// The handlers of a row variable that were looked up already.
struct FoundHandlers {
    /// The object of handlers that the lookup reads.
    handlers: LocalId,
    /// The name of the row variable.
    parameter: String,
    /// The local that holds the handlers.
    local: LocalId,
}

impl<'context, 'core> Lowering<'context, 'core> {
    /// Starts to lower a function with this code.
    pub(crate) fn new(context: &'context mut Context<'core>, body: &'core Body) -> Self {
        Lowering::inside(context, body, effects::shared_variables(body).into())
    }

    /// Starts to lower a closure or a clause inside of such a function, which has the same cells. They
    /// are not looked for again, because a function can have thousands of closures.
    pub(crate) fn inside(
        context: &'context mut Context<'core>,
        body: &'core Body,
        cells: Rc<[VariableId]>,
    ) -> Self {
        Lowering {
            context,
            body,
            locals: Vec::new(),
            blocks: vec![Vec::new()],
            variables: UnorderedMap::default(),
            places: UnorderedMap::default(),
            loops: UnorderedMap::default(),
            continue_blocks: Vec::new(),
            labels: 0,
            scope: TypeScope::default(),
            evidence: Vec::new(),
            needs: Vec::new(),
            handlers: None,
            exits: Vec::new(),
            unchecked: None,
            problem: None,
            cells,
            resumed: None,
            leaving: Vec::new(),
            turn: None,
            prologue: Vec::new(),
            prologue_at: 0,
            row_handlers: Vec::new(),
            empty_handlers: None,
            ready: 0,
            members: Vec::new(),
            direct_row: None,
            direct_row_allowed: true,
            marked_handlers: HandlersMark::Plain,
            rounds: None,
            at: None,
            start: None,
            gives: None,
            bound: Vec::new(),
        }
    }

    /// A new local.
    pub(crate) fn local(&mut self, name: &str, class: Class) -> Lowered<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).map_err(|_| too_many())?);
        self.locals.push(Local {
            name: name.to_owned(),
            class,
            site: self.at,
        });
        Ok(id)
    }

    /// A new local for values of a type.
    pub(crate) fn local_of(&mut self, name: &str, ty: &Ty) -> Lowered<LocalId> {
        let class = self.context.class(ty, &self.scope)?;
        self.local(name, class)
    }

    /// Adds a statement to the innermost block, and nothing for a panic in it, as `emit` does.
    pub(crate) fn push(&mut self, statement: Statement) {
        if let Some(block) = self.blocks.last_mut() {
            block.push(statement);
        }
    }

    /// A new local with a value.
    pub(crate) fn assign(&mut self, name: &str, ty: Ty, value: Value) -> Lowered<Valued> {
        let at = self.at;
        if self.context.is_profiled {
            self.at = self.place_of_new(&ty, &value);
        }
        let local = self.local_of(name, &ty);
        self.at = at;
        let local = local?;
        self.emit(Statement::Let(local, value));
        Ok(Valued { local, ty })
    }

    /// The place of the code that computes a value, which names its type if the value is a new
    /// object, for the profile of the memory (PRG-57).
    fn place_of_new(&mut self, ty: &Ty, value: &Value) -> Option<SiteId> {
        let is_typed = matches!(value, Value::New { .. } | Value::Array(_))
            || matches!((value, ty), (Value::Runtime(..), Ty::Array(_)));
        if is_typed {
            return self.context.sites.making(&ty.to_string(), self.at);
        }
        if matches!(value, Value::Closure(..)) {
            return self.context.sites.making("function", self.at);
        }
        self.at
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

    /// After a call and the check of its stop signal: if its result is of type `Never`, the call
    /// only ends by stopping, so the code goes no further. The `Panic` says so to the passes after
    /// the lowering, such as the counts, which must not let go of a value that only the code
    /// after a normal end would have given.
    pub(crate) fn came_back(&mut self, called: Valued) -> Lowered<Valued> {
        if called.ty == Ty::Never {
            let message = self
                .context
                .text("a call that never comes back came back")?;
            let message = self.assign("message", Ty::String, Value::Static(message))?;
            self.push(Statement::Panic(message.local));
        }
        Ok(called)
    }

    /// Lowers a block of code with `lower`, and gives back the statements and what `lower` gave.
    pub(crate) fn block<T>(
        &mut self,
        lower: impl FnOnce(&mut Self) -> Lowered<T>,
    ) -> Lowered<(Block, T)> {
        self.check_panic();
        self.blocks.push(Vec::new());
        let result = lower(self);
        self.check_panic();
        let statements = self.blocks.pop().unwrap_or_default();
        Ok((Block(statements), result?))
    }

    /// A new label.
    pub(crate) fn label(&mut self) -> LabelId {
        self.labels += 1;
        LabelId(self.labels)
    }

    /// Whether a loop of this function has a label: whether it is in this function.
    pub(crate) fn has_loop(&self, id: LoopId) -> bool {
        self.loops.get(&id.0).is_some()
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

    /// Where a `continue` of the loop `id` goes, if a block stands at its end instead of the
    /// loop's header.
    pub(crate) fn continue_block(&self, id: LoopId) -> Option<LabelId> {
        self.continue_blocks
            .iter()
            .rev()
            .find(|(other, _)| *other == id)
            .map(|(_, label)| *label)
    }

    /// Makes `label` the block that a `continue` of the loop `id` leaves.
    pub(crate) fn push_continue_block(&mut self, id: LoopId, label: LabelId) {
        self.continue_blocks.push((id, label));
    }

    /// Ends the innermost block that a `continue` leaves.
    pub(crate) fn pop_continue_block(&mut self) {
        self.continue_blocks.pop();
    }

    /// Remembers the local of a Core variable.
    pub(crate) fn bind(&mut self, variable: VariableId, local: LocalId) {
        self.variables.insert(variable, local);
        self.note_variable(variable, local);
    }

    /// Gives a Core variable its value, in a new cell if clauses share it: an object
    /// whose one field holds the value.
    pub(crate) fn bind_value(&mut self, variable: VariableId, local: LocalId) -> Lowered<()> {
        if !self.is_cell(variable) {
            let local = if self.body.variables[variable].is_mutable {
                local
            } else {
                self.own_local(variable, local)?
            };
            self.bind(variable, local);
            return Ok(());
        }
        let cell = self.local("cell", Class::Object)?;
        let fields = vec![local];
        self.emit(Statement::Let(cell, Value::New { tag: 0, fields }));
        self.bind(variable, cell);
        Ok(())
    }

    /// Gives a parameter its value. One that can change is the function's own variable: the
    /// caller keeps its value, and the function changes a copy of it.
    pub(crate) fn bind_parameter(&mut self, variable: VariableId, local: LocalId) -> Lowered<()> {
        let declared = &self.body.variables[variable];
        if !declared.is_mutable {
            self.bind(variable, local);
            return Ok(());
        }
        let ty = declared.ty.clone();
        let own = self.local_of(&declared.name.clone(), &ty)?;
        self.emit(Statement::Let(own, Value::Copy(local)));
        self.bind_value(variable, own)
    }

    /// Whether a Core variable lives in a cell, whose field 0 holds its value.
    pub(crate) fn is_cell(&self, variable: VariableId) -> bool {
        self.cells.contains(&variable)
    }

    /// Changes the class of the values that stop code with a token made in the current block.
    pub(crate) fn change_token(&mut self, token: LocalId, class: Class) -> Lowered<()> {
        let block = self.blocks.last_mut().ok_or(Problem::Broken("no block"))?;
        let made = block.iter_mut().rev().find_map(|statement| {
            if let Statement::Let(local, value @ Value::Token(_)) = statement
                && *local == token
            {
                Some(value)
            } else {
                None
            }
        });
        *made.ok_or(Problem::Broken("a token that was not made in this block"))? =
            Value::Token(class);
        Ok(())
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

    /// Says that the statements so far set up the handlers, so that the statements of the prologue
    /// come after them.
    pub(crate) fn setup_handlers_done(&mut self) {
        if let Some(block) = self.blocks.last() {
            self.prologue_at = block.len();
        }
        self.ready = self.locals.len();
    }

    /// Adds a statement to the prologue, which runs once at the start of the function.
    pub(crate) fn prologue(&mut self, statement: Statement) {
        self.prologue.push(statement);
    }

    /// The local that holds the handlers of a row variable, which is looked up once for each object
    /// of handlers and used again each time a closure with that effect row is called.
    pub(crate) fn cached_row_handlers(&mut self, parameter: &str) -> Option<LocalId> {
        let handlers = self.handlers?;
        let found = self
            .row_handlers
            .iter()
            .find(|found| found.handlers == handlers && found.parameter == parameter);
        found.map(|found| found.local)
    }

    /// Remembers where the handlers of a row variable are kept.
    pub(crate) fn remember_row_handlers(&mut self, parameter: &str, local: LocalId) {
        if let Some(handlers) = self.handlers {
            self.row_handlers.push(FoundHandlers {
                handlers,
                parameter: parameter.to_owned(),
                local,
            });
        }
    }

    /// The local that holds the empty object of handlers, created once in the prologue.
    pub(crate) fn empty_handlers(&mut self, object: StaticId) -> Lowered<LocalId> {
        if let Some(local) = self.empty_handlers {
            return Ok(local);
        }
        let local = self.local("handlers", Class::Object)?;
        self.prologue(Statement::Let(local, Value::Static(object)));
        self.empty_handlers = Some(local);
        Ok(local)
    }

    /// The closure at `position` of an evidence object that is known before the body runs, looked
    /// up once; otherwise a new local with the field, which is loaded where the call is.
    pub(crate) fn member_closure(
        &mut self,
        evidence: LocalId,
        position: u32,
    ) -> Lowered<Option<LocalId>> {
        let ready = usize::try_from(evidence.0).is_ok_and(|index| index < self.ready);
        if !ready {
            return Ok(None);
        }
        let found = self
            .members
            .iter()
            .find(|found| found.evidence == evidence && found.position == position);
        if let Some(found) = found {
            return Ok(Some(found.local));
        }
        let local = self.local("member", Class::Object)?;
        let value = Value::Field(evidence, position);
        self.prologue(Statement::Let(local, value));
        self.members.push(FoundMember {
            evidence,
            position,
            local,
        });
        Ok(Some(local))
    }

    /// Puts the prologue in its place in the innermost block, once the code after it is lowered.
    pub(crate) fn place_prologue(&mut self) {
        let prologue = mem::take(&mut self.prologue);
        self.forget_places(&prologue);
        if let Some(block) = self.blocks.last_mut() {
            let at = self.prologue_at.min(block.len());
            block.splice(at..at, prologue);
        }
    }

    /// Adds the function to the program, once its code is lowered.
    pub(crate) fn finish(
        mut self,
        id: FunctionId,
        name: String,
        parameters: Vec<LocalId>,
    ) -> Lowered<()> {
        self.check_panic();
        if let Some(problem) = self.problem.take() {
            return Err(problem);
        }
        self.place_prologue();
        self.note_function(id, &parameters)?;
        let statements = self.blocks.pop().unwrap_or_default();
        let function = Function {
            name,
            convention: Convention::Code,
            parameters,
            locals: self.locals,
            body: Block(statements),
        };
        self.context.define(id, function)
    }
}

fn too_many() -> Problem {
    Problem::NotYet(Feature::LargeProgram)
}
