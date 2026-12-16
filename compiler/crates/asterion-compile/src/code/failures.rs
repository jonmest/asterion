//! `Fail.raise`, `try`, and `?`.

use asterion_check::{Ty, TyId};
use asterion_core::{Arm, Effects, Expr, FieldPattern, Pattern, VariableId};
use asterion_diag::ErrorReported;
use asterion_resolve::{Argument, ExprId};
use asterion_span::NodeId;

use crate::code::data;
use crate::code::lowering::Lowering;

/// What a `try` around the code catches.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Handler {
    effect: TyId,
    variable: VariableId,
}

/// `Ok(value)` or `Err(error)` as a pattern.
struct Case {
    pattern: asterion_core::PatternId,
    /// What is inside.
    value: asterion_core::ExprId,
}

impl Lowering<'_, '_> {
    /// The effects of a call or `?`, with the handlers of `try` that catch them.
    pub(crate) fn effects(&mut self, id: ExprId) -> Result<Effects, ErrorReported> {
        let Some(row) = self.code.checked.effects.get(&id).copied() else {
            return Ok(Effects::none());
        };
        let mut handlers = Vec::new();
        if let Ty::Row(row) = self.code.checked.types.get(row) {
            // Effects that a type parameter stands for have no handler here, so they pass through
            // every `try`.
            for effect in &row.effects {
                let mut inner_first = self.handlers.iter().rev();
                let handler = inner_first.find(|handler| handler.effect == *effect);
                handlers.extend(handler.map(|handler| handler.variable));
            }
        }
        Ok(Effects {
            row: self.ty(Some(row), self.node(id))?,
            handlers: handlers.into(),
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
        let mut variables = Vec::new();
        let mut arguments = Vec::new();
        for ty in parameters {
            let variable = self.variable("value".to_owned(), ty);
            variables.push(variable);
            arguments.push(self.expressions.alloc(Expr::Variable(variable)));
        }
        let call = Expr::Apply {
            function,
            arguments: arguments.into(),
            effects: Effects {
                row: *effects,
                handlers: Box::default(),
            },
        };
        let closure = Expr::Closure {
            parameters: variables.into(),
            effects: *all,
            value: self.expressions.alloc(call),
        };
        let closure = self.after(steps, closure);
        Ok(self.expressions.alloc(closure))
    }

    /// `Fail.raise(error)`
    pub(crate) fn raise(
        &mut self,
        id: ExprId,
        arguments: &[Argument],
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let &[error] = &self.values(arguments)?[..] else {
            return Err(self.broken(node, "there is one error"));
        };
        let effects = self.effects(id)?;
        Ok(Expr::Raise { error, effects })
    }

    /// `Fail.raise` without an argument after it.
    pub(crate) fn raise_function(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let asterion_core::Ty::Function {
            parameters,
            effects,
            ..
        } = self.ty_of(id)?
        else {
            return Err(self.broken(node, "`raise` is not a function"));
        };
        let [ty] = &parameters[..] else {
            return Err(self.broken(node, "there is one error"));
        };
        let parameter = self.variable("error".to_owned(), ty.clone());
        let error = self.expressions.alloc(Expr::Variable(parameter));
        let raise = Expr::Raise {
            error,
            effects: Effects {
                row: (*effects).clone(),
                handlers: Box::default(),
            },
        };
        Ok(Expr::Closure {
            parameters: [parameter].into(),
            effects: *effects,
            value: self.expressions.alloc(raise),
        })
    }

    // [EFF-19]
    pub(crate) fn try_(&mut self, id: ExprId, value: ExprId) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let Some(effect) = self.code.checked.caught.get(&id).copied() else {
            return Err(self.broken(node, "it is not known what `try` catches"));
        };
        let ty = self.ty(Some(effect), node)?;
        let variable = self.variable("handler".to_owned(), ty);
        self.handlers.push(Handler { effect, variable });
        let value = self.expr(value);
        self.handlers.pop();
        Ok(Expr::Try {
            handler: variable,
            value: value?,
        })
    }

    /// `result?` becomes a `match`, whose arm for `Err` fails.
    // [EFF-18]
    pub(crate) fn question(&mut self, id: ExprId, value: ExprId) -> Result<Expr, ErrorReported> {
        let result = self.expr(value)?;
        let Some(Ty::Named(_, parts)) = self.code.ty(value) else {
            // The code never gets to the question mark.
            return Ok(self.expressions[result].clone());
        };
        let node = self.node(id);
        let &[ok, error] = &parts[..] else {
            return Err(self.broken(node, "a `Result` has two type arguments"));
        };
        let ok = self.case("Ok", "value", ok, node)?;
        let err = self.case("Err", "error", error, node)?;
        let raise = Expr::Raise {
            error: err.value,
            effects: self.effects(id)?,
        };
        let succeeds = Arm {
            pattern: ok.pattern,
            condition: None,
            value: ok.value,
        };
        let fails = Arm {
            pattern: err.pattern,
            condition: None,
            value: self.expressions.alloc(raise),
        };
        Ok(Expr::Match {
            value: result,
            arms: [succeeds, fails].into(),
        })
    }

    fn case(
        &mut self,
        variant: &str,
        name: &str,
        ty: TyId,
        node: NodeId,
    ) -> Result<Case, ErrorReported> {
        let ty = self.ty(Some(ty), node)?;
        let variable = self.variable(name.to_owned(), ty);
        let field = FieldPattern {
            name: data::field_name(0),
            pattern: self.patterns.alloc(Pattern::Variable(variable, None)),
        };
        let pattern = Pattern::Fields {
            variant: Some(variant.to_owned()),
            fields: [field].into(),
        };
        Ok(Case {
            pattern: self.patterns.alloc(pattern),
            value: self.expressions.alloc(Expr::Variable(variable)),
        })
    }
}
