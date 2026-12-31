//! The handlers that a function has in locals of their own: those that it got as arguments, those that a clause
//! captured, and those that a closure looked up (EFF-08, decision 0117).

use asterion_abi::RuntimeFunction;
use asterion_core::{Effects, ExprId, Ty, Used};
use asterion_mir::{Class, Holds, LocalId, Statement, Value};

use crate::code::function::Lowering;
use crate::effects::direct;
use crate::effects::exits::Exit;
use crate::evidence::builder::Builder;
use crate::problem::{Lowered, Problem};
use crate::statics;
use crate::types;

/// The handler of an effect in a local of its own.
#[derive(Debug, Clone)]
pub(crate) struct OwnHandler {
    pub(crate) effect: Ty,
    pub(crate) local: LocalId,
}

/// The handlers that a function has.
#[derive(Debug, Default)]
pub(crate) struct OwnHandlers {
    /// Those that all of its code has.
    everywhere: Vec<OwnHandler>,
    /// Those that were looked up in the current block or in one around it.
    looked_up: Vec<OwnHandler>,
    /// The effects whose handlers are parameters that the function does not have yet.
    pub(crate) wanted: Vec<Ty>,
}

impl OwnHandlers {
    fn get(&self, effect: &Ty) -> Option<LocalId> {
        let mut all = self.all();
        let found = all.find(|own| own.effect == *effect);
        found.map(|own| own.local)
    }

    fn all(&self) -> impl Iterator<Item = &OwnHandler> {
        self.everywhere.iter().chain(&self.looked_up)
    }

    pub(crate) fn add(&mut self, handler: OwnHandler) {
        self.everywhere.push(handler);
    }

    /// How many were looked up so far, for `forget_from` at the end of a block.
    pub(crate) fn known_so_far(&self) -> usize {
        self.looked_up.len()
    }

    /// Forgets those that only a block had which ends here.
    pub(crate) fn forget_from(&mut self, count: usize) {
        self.looked_up.truncate(count);
    }
}

/// A new local for a handler that is not counted, because it lives longer than the code that gets it.
pub(crate) fn borrowed<'core>(
    builder: &mut impl Builder<'core>,
    effect: &Ty,
) -> Lowered<OwnHandler> {
    let marked = builder.context().handled(effect)?;
    let local = builder.add_local("handler", Class::Number)?;
    builder.mark(local, Holds::Handler(marked));
    Ok(OwnHandler {
        effect: effect.clone(),
        local,
    })
}

/// Looks up the handler of an effect under a key in an object of handlers.
pub(crate) fn look_up<'core>(
    builder: &mut impl Builder<'core>,
    effect: &Ty,
    handlers: LocalId,
    key: LocalId,
) -> Lowered<LocalId> {
    let marked = builder.context().handled(effect)?;
    let local = builder.add_local("handler", Class::Object)?;
    builder.mark(local, Holds::Handler(marked));
    let found = Value::Runtime(RuntimeFunction::Handler, vec![handlers, key]);
    builder.add(Statement::Let(local, found));
    Ok(local)
}

impl Lowering<'_, '_> {
    /// The handler of an effect that no `handle` in the function catches.
    pub(crate) fn own_handler(&mut self, effect: &Ty) -> Lowered<LocalId> {
        if let Some(found) = self.own.get(effect) {
            return Ok(found);
        }
        let handlers = self.handlers.ok_or(Problem::Broken(
            "an operation in a function without handlers",
        ))?;
        let lower = |this: &mut Self| {
            let key = this.type_text(effect)?;
            look_up(this, effect, handlers, key)
        };
        let effect = effect.clone();
        // An operation that never comes back happens at most once, also in a loop.
        if self.is_in_loop() && direct::can_go_on(self.context.core, &effect) {
            let local = self.before_code(lower)?;
            self.own.everywhere.push(OwnHandler { effect, local });
            return Ok(local);
        }
        let local = lower(self)?;
        self.own.looked_up.push(OwnHandler { effect, local });
        Ok(local)
    }

    /// Whether the current code can run several times while the function runs once.
    fn is_in_loop(&self) -> bool {
        self.rounds.is_some() || self.exits.iter().any(|exit| matches!(exit, Exit::Loop(_)))
    }

    /// The handlers that a called function gets as arguments of their own.
    pub(crate) fn handler_arguments(
        &mut self,
        effects: &Effects,
        used: &Used,
    ) -> Lowered<Vec<LocalId>> {
        let mut arguments = Vec::new();
        for effect in self.context.direct.of(used.function).to_vec() {
            let passed = self.passed_effect(effects, &effect, used)?;
            arguments.push(self.handler_of(effects, &passed)?);
        }
        Ok(arguments)
    }

    /// The effect in the row of a call that an effect in the type of the called function stands for.
    fn passed_effect(&self, effects: &Effects, effect: &Ty, used: &Used) -> Lowered<Ty> {
        if !statics::has_parameter(effect) {
            return Ok(effect.clone());
        }
        let passed = self.called_type(effect, used)?;
        let row = types::effects_of(&effects.row)?;
        if row.contains(&passed) {
            return Ok(passed);
        }
        let versions = row.iter();
        let versions: Vec<&Ty> = versions
            .filter(|other| direct::id_of(other) == direct::id_of(effect))
            .collect();
        match versions.as_slice() {
            [only] => Ok((*only).clone()),
            [..] => Ok(passed),
        }
    }

    /// The keys that the closure of a function as a value captures, to look up the handlers that the function gets.
    /// Only the code that makes the closure knows the types in them. The others are known to everybody.
    pub(crate) fn captured_keys(&mut self, used: &Used) -> Lowered<Vec<LocalId>> {
        let mut keys = Vec::new();
        for effect in self.context.direct.of(used.function).to_vec() {
            if statics::has_parameter(&effect) {
                let passed = self.called_type(&effect, used)?;
                keys.push(self.type_text(&passed)?);
            }
        }
        Ok(keys)
    }

    /// The handlers of the function that code uses which runs in another function: a clause, or the code of a `handle`
    /// on a fiber. Both end before this function does.
    pub(crate) fn handlers_used_in(&self, code: &[ExprId]) -> Lowered<Vec<OwnHandler>> {
        let mut found: Vec<OwnHandler> = Vec::new();
        for own in self.own.all() {
            if found.iter().any(|other| other.effect == own.effect) {
                continue;
            }
            for code in code {
                if direct::uses(self.body, *code, &own.effect)? {
                    found.push(own.clone());
                    break;
                }
            }
        }
        Ok(found)
    }

    /// Reads handlers that the closure `itself` captured from the field `field` on, which it moves past them.
    pub(crate) fn read_handlers(
        &mut self,
        captured: &[OwnHandler],
        itself: LocalId,
        field: &mut u32,
    ) -> Lowered<()> {
        for handler in captured {
            let own = borrowed(self, &handler.effect)?;
            self.emit(Statement::Let(own.local, Value::Field(itself, *field)));
            self.own.add(own);
            *field += 1;
        }
        Ok(())
    }
}
