//! What a function computes once before its own code: the handlers that calls in a loop need, the closures of functions
//! of traits, and the empty object of handlers.

use std::mem;

use crate::code::function::Lowering;
use crate::problem::Lowered;
use asterion_mir::Value;
use asterion_mir::{Class, LocalId, Statement, StaticId};

/// The closure of a function of a trait in an object of evidence.
pub(super) struct FoundMember {
    /// The object of evidence.
    evidence: LocalId,
    /// The position of the closure in it.
    position: u32,
    /// The local that holds the closure.
    local: LocalId,
}

/// The handlers of a row variable that were looked up already.
pub(super) struct FoundHandlers {
    /// The object of handlers that the lookup reads.
    handlers: LocalId,
    /// The name of the row variable.
    parameter: String,
    /// The local that holds the handlers.
    local: LocalId,
}

impl Lowering<'_, '_> {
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

    /// Adds what `lower` emits to the prologue.
    pub(crate) fn before_code<T>(
        &mut self,
        lower: impl FnOnce(&mut Self) -> Lowered<T>,
    ) -> Lowered<T> {
        self.blocks.push(Vec::new());
        let result = lower(self);
        let statements = self.blocks.pop().unwrap_or_default();
        self.prologue.extend(statements);
        result
    }
}
