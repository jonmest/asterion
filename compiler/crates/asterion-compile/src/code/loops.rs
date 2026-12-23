//! Loops, and what leaves them (section 5 of the expressions chapter).

use asterion_check::{Ty, Use};
use asterion_core::{
    Arm, Effects, Expr, FieldPattern, Holds, LoopId, Pattern, Step, Variable, VariableId,
};
use asterion_diag::ErrorReported;
use asterion_resolve::{ExprId, PatternId, SignatureKind};
use asterion_span::{ItemId, NodeId};

use crate::code::data;
use crate::code::lowering::Lowering;

/// `for pattern in items { body }`
#[derive(Clone, Copy)]
struct For {
    id: ExprId,
    pattern: PatternId,
    items: ExprId,
    body: ExprId,
}

/// The types of a loop with `for`.
struct Round {
    items: asterion_core::Ty,
    state: asterion_core::Ty,
}

impl Lowering<'_, '_> {
    /// `for` and `while`. Returns `None` for everything else.
    // [EXP-19], [EXP-20]
    pub(crate) fn repeat(&mut self, id: ExprId) -> Result<Option<Expr>, ErrorReported> {
        let content = &self.code.body.expressions[id].content;
        if let asterion_resolve::Expr::For {
            pattern,
            items,
            body,
        } = *content
        {
            let parts = For {
                id,
                pattern,
                items,
                body,
            };
            return self.for_(parts).map(Some);
        }
        if let asterion_resolve::Expr::While { condition, body } = *content {
            let condition = self.expr(condition)?;
            return self
                .loop_(|this, end| {
                    let body = this.expr(body)?;
                    Ok(this.choice(condition, body, end))
                })
                .map(Some);
        }
        if let asterion_resolve::Expr::WhileLet {
            pattern,
            value,
            body,
        } = *content
        {
            let value = self.expr(value)?;
            return self
                .loop_(|this, end| {
                    let fits = this.fitting(pattern, body)?;
                    Ok(this.or_else(value, fits, end))
                })
                .map(Some);
        }
        Ok(None)
    }

    /// Asks `Iter` for the next element in each round. The state is kept in a variable, which has
    /// its new value before the block runs, so that `continue` works (EXP-21).
    // [EXP-19]
    fn for_(&mut self, parts: For) -> Result<Expr, ErrorReported> {
        let For {
            id,
            pattern,
            items,
            body,
        } = parts;
        let node = self.node(id);
        // The items never have a value, so the loop never starts.
        let Some(next) = self.code.checked.functions.get(&id) else {
            let items = self.expr(items)?;
            return Ok(self.expressions[items].clone());
        };
        // The function for the next value of a channel or a stream is one of no trait.
        let signatures = self.code.context.signatures;
        if signatures(next.item).is_some_and(|signature| signature.enclosing.is_none()) {
            return self.for_source(next, parts);
        }
        let start = self.start_of(next, node)?;
        let Round {
            items: items_ty,
            state: state_ty,
        } = self.types_of_round(id, items)?;
        let value = self.expr(items)?;
        let kept = self.variable("items".to_owned(), items_ty);
        let state = self.variables.alloc(Variable {
            name: "state".to_owned(),
            ty: state_ty.clone(),
            is_mutable: true,
            holds: Holds::Value,
        });
        let first = self.ask(&start, &[kept], Effects::none(), node)?;
        let steps = [self.keep(kept, value), self.keep(state, first)];
        let new = self.variable("next".to_owned(), state_ty);
        let next = self.ask(next, &[kept, state], Effects::none(), node)?;
        let repeated = self.loop_(|this, end| {
            let item = this.pattern(pattern)?;
            let round = this.expr(body)?;
            let new_value = this.expressions.alloc(Expr::Variable(new));
            let change = this.expressions.alloc(Expr::Assign {
                variable: state,
                value: new_value,
            });
            let step = Step {
                pattern: this.patterns.alloc(Pattern::Any),
                value: change,
            };
            let steps = [step].into();
            let fits = Arm {
                pattern: this.found_pattern(item, new),
                condition: None,
                value: this.expressions.alloc(Expr::Block {
                    steps,
                    value: round,
                }),
            };
            Ok(this.or_else(next, fits, end))
        })?;
        Ok(self.after(steps.into(), repeated))
    }

    /// `for value in channel { ... }` is `while let Some(value) = channel.receive() { ... }` with a
    /// channel that is found once, and the same with `next` for a stream of files.
    // [EXP-19]
    fn for_source(&mut self, next: &Use, parts: For) -> Result<Expr, ErrorReported> {
        let node = self.node(parts.id);
        let ty = self.ty_of(parts.items)?;
        let value = self.expr(parts.items)?;
        let source = self.variable("source".to_owned(), ty);
        let steps = [self.keep(source, value)];
        let effects = self.effects(parts.id)?;
        let next = self.ask(next, &[source], effects, node)?;
        let repeated = self.loop_(|this, end| {
            let item = this.pattern(parts.pattern)?;
            let fits = Arm {
                pattern: this.some(item),
                condition: None,
                value: this.expr(parts.body)?,
            };
            Ok(this.or_else(next, fits, end))
        })?;
        Ok(self.after(steps.into(), repeated))
    }

    /// `Some((item, next))`
    fn found_pattern(
        &mut self,
        item: asterion_core::PatternId,
        next: VariableId,
    ) -> asterion_core::PatternId {
        let next = self.patterns.alloc(Pattern::Variable(next, None));
        let pair = self.patterns.alloc(Pattern::Tuple([item, next].into()));
        self.some(pair)
    }

    fn some(&mut self, pattern: asterion_core::PatternId) -> asterion_core::PatternId {
        let field = FieldPattern {
            name: data::field_name(0),
            pattern,
        };
        self.patterns.alloc(Pattern::Fields {
            variant: Some("Some".to_owned()),
            fields: [field].into(),
        })
    }

    /// Calls a function that gives the next element.
    fn ask(
        &mut self,
        function: &Use,
        arguments: &[VariableId],
        effects: Effects,
        node: NodeId,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let used = self.used(function, node)?;
        let arguments = arguments.iter();
        let arguments = arguments.map(|id| self.expressions.alloc(Expr::Variable(*id)));
        let arguments = arguments.collect();
        Ok(self.expressions.alloc(Expr::Call {
            used,
            arguments,
            effects,
        }))
    }

    /// `Iter.start` for the same type as `Iter.next`.
    fn start_of(&mut self, next: &Use, node: NodeId) -> Result<Use, ErrorReported> {
        let start = self.start(next.item);
        let item = start.ok_or_else(|| self.broken(node, "`Iter` has no `start`"))?;
        Ok(Use {
            item,
            ..next.clone()
        })
    }

    fn start(&self, next: ItemId) -> Option<ItemId> {
        let signatures = self.code.context.signatures;
        let around = signatures(next)?.enclosing?;
        let SignatureKind::Trait(declared) = &signatures(around.item)?.kind else {
            return None;
        };
        let mut members = declared.members.iter();
        let is_start = |name| self.code.project.text(name) == "start";
        let start = members.find(|member| is_start(member.name))?;
        Some(start.item)
    }

    fn types_of_round(&mut self, id: ExprId, items: ExprId) -> Result<Round, ErrorReported> {
        let types = &self.code.checked.types;
        let mut state = None;
        // `Option[(Item, State)]`
        if let Some(found) = self.code.checked.rounds.get(&id)
            && let Ty::Named(_, found) = types.get(*found)
            && let [found] = found[..]
            && let Ty::Tuple(parts) = types.get(found)
        {
            state = parts.get(1).copied();
        }
        Ok(Round {
            items: self.ty_of(items)?,
            state: self.ty(state, self.node(id))?,
        })
    }

    /// `return`, `break`, and `continue`. Returns `None` for everything else.
    // [EXP-21], [EXP-22]
    pub(crate) fn jump(&mut self, id: ExprId) -> Result<Option<Expr>, ErrorReported> {
        let node = self.node(id);
        let content = &self.code.body.expressions[id].content;
        if let asterion_resolve::Expr::Return(value) = *content {
            return Ok(Some(Expr::Return(self.optional(value)?)));
        }
        let is_break = matches!(content, asterion_resolve::Expr::Break);
        if is_break || matches!(content, asterion_resolve::Expr::Continue) {
            let around = self.loops.last().copied();
            let around = around.ok_or_else(|| self.broken(node, "there is no loop around this"))?;
            return Ok(Some(if is_break {
                Expr::Break(around)
            } else {
                Expr::Continue(around)
            }));
        }
        Ok(None)
    }

    /// Creates a loop. What `round` gets ends the loop.
    // [EXP-20]
    fn loop_(
        &mut self,
        round: impl FnOnce(&mut Self, asterion_core::ExprId) -> Result<Expr, ErrorReported>,
    ) -> Result<Expr, ErrorReported> {
        let id = LoopId(self.loop_count);
        self.loop_count += 1;
        let end = self.expressions.alloc(Expr::Break(id));
        self.loops.push(id);
        let round = round(self, end);
        self.loops.pop();
        let body = self.expressions.alloc(round?);
        Ok(Expr::Loop { id, body })
    }
}
