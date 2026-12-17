//! Operations, `handle`, and which handlers a call uses.

use std::mem;

use asterion_check::{Ty, TyId};
use asterion_core::{Effects, Expr, Return, VariableId};
use asterion_diag::ErrorReported;
use asterion_resolve::{Argument, Clause, ExprId, ReturnClause};
use asterion_span::{ItemId, NodeId, Symbol};

use crate::code::effects::failures::Parts;
use crate::code::functions::{Ordered, Parameters};
use crate::code::lowering::{Lowering, PassedOn};

/// A `try` or `handle` around the code, for one effect.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Handler {
    pub(crate) effect: TyId,
    pub(crate) variable: VariableId,
}

/// `Store.load`
#[derive(Clone, Copy)]
pub(crate) struct Operation {
    pub(crate) effect: ItemId,
    pub(crate) name: Symbol,
}

/// The effects of an operation that is called.
struct Performed {
    /// The effect that it belongs to.
    own: Effects,
    /// How it can fail.
    failure: Option<Failure>,
}

struct Failure {
    parts: Parts,
    effects: Effects,
}

impl Lowering<'_, '_> {
    /// The effects of a call or `?`, with the handlers around it that catch them.
    pub(crate) fn effects(&mut self, id: ExprId) -> Result<Effects, ErrorReported> {
        let Some(row) = self.code.checked.effects.get(&id).copied() else {
            return Ok(Effects::none());
        };
        let Ty::Row(effects) = self.code.checked.types.get(row) else {
            return Err(self.broken(self.node(id), "these are not effects"));
        };
        self.handled(&effects.effects, self.node(id))
    }

    fn handled(&mut self, effects: &[TyId], node: NodeId) -> Result<Effects, ErrorReported> {
        let mut row = Vec::new();
        let mut handlers = Vec::new();
        for effect in effects {
            row.push(self.ty(Some(*effect), node)?);
            // Effects that a type parameter stands for have no handler here, so they pass through
            // every handler.
            let mut inner_first = self.handlers.iter().rev();
            let handler = inner_first.find(|handler| handler.effect == *effect);
            handlers.extend(handler.map(|handler| handler.variable));
        }
        Ok(Effects {
            row: asterion_core::Ty::Row(row.into()),
            handlers: handlers.into(),
        })
    }

    /// `Store.load(id)`
    pub(crate) fn operation_call(
        &mut self,
        id: ExprId,
        operation: Operation,
        arguments: &[Argument],
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let Ordered { steps, arguments } = self.ordered(id, None, arguments)?;
        let row = self.code.checked.effects.get(&id).copied();
        let ok = self.code.checked.expressions.get(&id).copied();
        let (Some(row), Some(ok)) = (row, ok) else {
            return Err(self.broken(node, "an operation was not checked"));
        };
        let performed = self.performed(row, ok, operation, node)?;
        let performed = self.perform(operation, performed, arguments, node)?;
        Ok(self.after(steps, performed))
    }

    /// Takes the effects of an operation apart: its own one, and `Fail` if it can fail.
    fn performed(
        &mut self,
        row: TyId,
        ok: TyId,
        operation: Operation,
        node: NodeId,
    ) -> Result<Performed, ErrorReported> {
        let Ty::Row(row) = self.code.checked.types.get(row) else {
            return Err(self.broken(node, "an operation has no effect"));
        };
        let mut own = None;
        let mut failure = None;
        for effect in &row.effects {
            let Ty::Effect(item, arguments) = self.code.checked.types.get(*effect) else {
                return Err(self.broken(node, "an operation has the effects of a parameter"));
            };
            let effects = self.handled(&[*effect], node)?;
            if *item == operation.effect {
                own = Some(effects);
            } else if let &[error] = &arguments[..] {
                let parts = Parts { ok, error };
                failure = Some(Failure { parts, effects });
            }
        }
        let own = own.ok_or_else(|| self.broken(node, "an operation has no effect"))?;
        Ok(Performed { own, failure })
    }

    // [EFF-44]
    fn perform(
        &mut self,
        operation: Operation,
        performed: Performed,
        arguments: Box<[asterion_core::ExprId]>,
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        let Performed { own, failure } = performed;
        let perform = Expr::Perform {
            operation: self.code.project.text(operation.name),
            arguments,
            effects: own,
        };
        let Some(Failure { parts, effects }) = failure else {
            return Ok(perform);
        };
        let answer = self.expressions.alloc(perform);
        self.unwrap(answer, parts, effects, node)
    }

    /// `Store.load` without arguments after it.
    pub(crate) fn operation(
        &mut self,
        id: ExprId,
        operation: Operation,
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let (ty, Some(Ty::Function(function))) = (self.ty_of(id)?, self.code.ty(id)) else {
            return Err(self.broken(node, "an operation is not a function"));
        };
        let asterion_core::Ty::Function {
            parameters,
            effects,
            ..
        } = ty
        else {
            return Err(self.broken(node, "an operation is not a function"));
        };
        let PassedOn {
            variables,
            arguments,
        } = self.pass_through(parameters);
        // Whoever calls the function provides the handlers.
        let around = mem::take(&mut self.handlers);
        let performed = self.performed(function.row, function.result, operation, node);
        self.handlers = around;
        let value = self.perform(operation, performed?, arguments, node)?;
        Ok(Expr::Closure {
            parameters: variables,
            effects: *effects,
            value: self.expressions.alloc(value),
        })
    }

    /// `handle value { clauses }`
    // [EFF-11]
    pub(crate) fn handle(
        &mut self,
        id: ExprId,
        value: ExprId,
        clauses: &[Clause],
        on_return: Option<ReturnClause>,
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let effects = self.code.checked.handled.get(&id);
        let effects = effects.ok_or_else(|| self.broken(node, "a `handle` was not checked"))?;
        // The clauses use the handlers further out (EFF-12).
        let mut handlers: Vec<(Handler, Vec<asterion_core::Clause>)> = Vec::new();
        for (clause, effect) in clauses.iter().zip(effects) {
            let lowered = self.clause(clause)?;
            let known = handlers
                .iter_mut()
                .find(|(handler, _)| handler.effect == *effect);
            if let Some((_, clauses)) = known {
                clauses.push(lowered);
                continue;
            }
            let ty = self.ty(Some(*effect), node)?;
            let effect = *effect;
            let variable = self.variable("handler".to_owned(), ty);
            handlers.push((Handler { effect, variable }, vec![lowered]));
        }
        let on_return = on_return.map(|clause| self.on_return(clause)).transpose()?;
        let count = self.handlers.len();
        self.handlers
            .extend(handlers.iter().map(|(handler, _)| *handler));
        let value = self.expr(value);
        self.handlers.truncate(count);
        let handlers = handlers
            .into_iter()
            .map(|(handler, clauses)| asterion_core::Handler {
                variable: handler.variable,
                clauses: clauses.into(),
            });
        Ok(Expr::Handle {
            handlers: handlers.collect(),
            value: value?,
            on_return,
        })
    }

    fn clause(&mut self, clause: &Clause) -> Result<asterion_core::Clause, ErrorReported> {
        let Parameters { variables, steps } = self.parameters(clause.parameters.iter().copied())?;
        Ok(asterion_core::Clause {
            operation: self.code.project.text(clause.operation),
            parameters: variables.into(),
            value: self.after_steps(steps, clause.value)?,
        })
    }

    fn on_return(&mut self, clause: ReturnClause) -> Result<Return, ErrorReported> {
        let Parameters { variables, steps } = self.parameters([clause.pattern].into_iter())?;
        let &[parameter] = &variables[..] else {
            return Err(self.broken(NodeId::ROOT, "`return` has one value"));
        };
        Ok(Return {
            parameter,
            value: self.after_steps(steps, clause.value)?,
        })
    }

    /// A function with the effects `E`, where more effects are allowed. Whoever calls it passes the
    /// handlers for all of them, so a closure around it hands over only those for `E`.
    // [EFF-30]
    pub(crate) fn widen(
        &mut self,
        id: ExprId,
        function: asterion_core::ExprId,
        wanted: TyId,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        let node = self.node(id);
        let (ty, wanted) = (self.ty_of(id)?, self.ty(Some(wanted), node)?);
        let functions = (ty.clone(), wanted);
        let (
            asterion_core::Ty::Function {
                parameters,
                effects,
                ..
            },
            asterion_core::Ty::Function { effects: all, .. },
        ) = functions
        else {
            return Err(self.broken(node, "only functions have effects"));
        };
        if let Expr::Closure { effects, .. } = &mut self.expressions[function] {
            *effects = *all;
            return Ok(function);
        }
        let mut steps = Vec::new();
        let function = if let Expr::Variable(_) = self.expressions[function] {
            function
        } else {
            let variable = self.variable("function".to_owned(), ty);
            steps.push(self.keep(variable, function));
            self.expressions.alloc(Expr::Variable(variable))
        };
        let PassedOn {
            variables,
            arguments,
        } = self.pass_through(parameters);
        let call = Expr::Apply {
            function,
            arguments,
            effects: Effects {
                row: *effects,
                handlers: Box::default(),
            },
        };
        let closure = Expr::Closure {
            parameters: variables,
            effects: *all,
            value: self.expressions.alloc(call),
        };
        let closure = self.after(steps, closure);
        Ok(self.expressions.alloc(closure))
    }
}
