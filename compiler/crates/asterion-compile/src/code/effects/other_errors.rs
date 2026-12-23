//! `parse(text).ok_or(NotAnAmount)?` and `load(id).map_err(Broke)?`, which put another error in the
//! place of one and fail with it, without the `Result`s that the calls would make (EFF-18).

use asterion_check::{Ty, TyId};
use asterion_core::{Clause, Expr, ExprId as CoreId, Handler as CoreHandler, Pattern};
use asterion_diag::ErrorReported;
use asterion_resolve::{Constructor, Expr as Code, ExprId, LocalId, Mutability};
use asterion_span::NodeId;

use crate::code::effects::failures::Kept;
use crate::code::effects::handlers::Handler;
use crate::code::lowering::Lowering;

/// What becomes of the first error.
#[derive(Debug, Clone, Copy)]
enum Change {
    /// `ok_or(error)`: this takes its place.
    Replaced(ExprId),
    /// `map_err(change)`: this function makes the new one from it.
    Changed(ExprId),
}

/// When the new error is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Moment {
    /// It makes no difference: it is only put together from what is there already.
    Any,
    /// After the first call has ended, with its `defer` expressions.
    AfterCall,
}

/// A value whose error changes, and `?` after that.
#[derive(Debug, Clone, Copy)]
struct Changed {
    /// The `?`.
    question: ExprId,
    /// The call of `ok_or` or `map_err`.
    call: ExprId,
    /// What stands before its dot.
    receiver: ExprId,
    change: Change,
    moment: Moment,
}

impl Lowering<'_, '_> {
    /// The code for `value?` if `value` is a call of `ok_or` or `map_err` whose argument can as well
    /// wait until there is an error, and otherwise `None`.
    pub(crate) fn other_error(
        &mut self,
        question: ExprId,
        value: ExprId,
    ) -> Result<Option<Expr>, ErrorReported> {
        let Some(changed) = self.changed_error(question, value) else {
            return Ok(None);
        };
        // A handler runs before the `defer` expressions of the code that failed.
        if changed.moment == Moment::Any
            && !self.is_operation(changed.receiver)
            && let Some(effect) = self.code.checked.caught.get(&changed.receiver).copied()
        {
            return self.instead_of_kept(changed, effect).map(Some);
        }
        let Some(Ty::Named(of, parts)) = self.code.ty(changed.receiver) else {
            return Ok(None);
        };
        let is_option = self.code.context.option() == Some(*of);
        let error = parts.get(1).copied().filter(|_| !is_option);
        let (Some(ok), true) = (parts.first().copied(), is_option || error.is_some()) else {
            return Ok(None);
        };
        self.instead_of_value(changed, ok, error).map(Some)
    }

    fn changed_error(&self, question: ExprId, call: ExprId) -> Option<Changed> {
        let content = &self.code.body.expressions[call].content;
        let Code::MethodCall {
            receiver,
            arguments,
            ..
        } = content
        else {
            return None;
        };
        let [argument] = &arguments[..] else {
            return None;
        };
        // `ok_or` or `map_err` itself keeps a failure of its argument (EFF-50).
        if self.code.checked.caught.get(&call).is_some() {
            return None;
        }
        let argument = argument.value;
        let function = self.code.checked.functions.get(&call)?.item;
        let is_from = |module, name| {
            self.code
                .context
                .is_library_function(function, module, name)
        };
        let replaces = is_from("std/result", "ok_or") || is_from("std/option", "ok_or");
        let change = if replaces && self.can_wait(argument) {
            Change::Replaced(argument)
        } else if is_from("std/result", "map_err") && self.is_function(argument) {
            Change::Changed(argument)
        } else {
            return None;
        };
        Some(Changed {
            question,
            call,
            receiver: *receiver,
            change,
            moment: self.moment(argument),
        })
    }

    fn moment(&self, argument: ExprId) -> Moment {
        let content = &self.code.body.expressions[argument].content;
        let is_simple = if let Code::Closure(closure) = content {
            self.is_fixed(closure.value)
        } else {
            self.is_fixed(argument)
        };
        if is_simple {
            Moment::Any
        } else {
            Moment::AfterCall
        }
    }

    /// Whether this code gives the same whenever it runs: it needs no variable that can change.
    fn is_fixed(&self, id: ExprId) -> bool {
        self.is_put_together(id, |local| {
            self.code.body.locals[local].mutability == Mutability::Fixed
        })
    }

    /// Whether it makes no difference if this code runs.
    fn can_wait(&self, id: ExprId) -> bool {
        self.is_put_together(id, |_| true)
    }

    /// Whether this code only makes a value of what is there already, with variables that `fits` takes.
    fn is_put_together(&self, id: ExprId, fits: impl Fn(LocalId) -> bool) -> bool {
        let mut open = vec![id];
        while let Some(id) = open.pop() {
            let content = &self.code.body.expressions[id].content;
            if let Code::Call {
                function,
                arguments,
            } = content
                && self.is_constructor(*function)
            {
                open.extend(arguments.iter().map(|argument| argument.value));
            } else if let Code::Record { fields, .. } = content {
                open.extend(fields.iter().map(|field| field.value));
            } else if let Code::Field { value, .. } = content {
                open.push(*value);
            } else if let Code::Local(local) = content {
                if !fits(*local) {
                    return false;
                }
            } else if !matches!(
                content,
                Code::Literal(_) | Code::Const(_) | Code::Constructor(_)
            ) {
                return false;
            }
        }
        true
    }

    /// Whether this is a function that is written there, or the name of one.
    fn is_function(&self, id: ExprId) -> bool {
        let content = &self.code.body.expressions[id].content;
        matches!(content, Code::Closure(_) | Code::Function(_)) || self.is_constructor(id)
    }

    fn is_constructor(&self, id: ExprId) -> bool {
        matches!(
            self.code.body.expressions[id].content,
            Code::Constructor(
                Constructor::Variant { .. }
                    | Constructor::Unqualified { .. }
                    | Constructor::Type(_)
            )
        )
    }

    /// For a call that can fail: catches the failure, and fails with the other error there.
    fn instead_of_kept(&mut self, changed: Changed, effect: TyId) -> Result<Expr, ErrorReported> {
        let node = self.node(changed.receiver);
        let Ty::Effect(_, arguments) = self.code.checked.types.get(effect) else {
            return Err(self.broken(node, "this is not an effect"));
        };
        let error = arguments.first().copied();
        let error = self.ty(error, node)?;
        let parameter = self.variable("error".to_owned(), error);
        let raise = self.raise_other(changed, Some(parameter))?;
        let ty = self.ty(Some(effect), node)?;
        let variable = self.variable("handler".to_owned(), ty);
        self.kept.push(Kept {
            call: changed.receiver,
            handler: Handler { effect, variable },
        });
        let value = self.content(changed.receiver);
        self.kept.pop();
        let value = self.expressions.alloc(value?);
        let clause = Clause {
            operation: "raise".to_owned(),
            type_parameters: Box::default(),
            evidence: Box::default(),
            traits: Box::default(),
            owners: Box::default(),
            fixed: Box::default(),
            parameters: [parameter].into(),
            value: raise,
        };
        let handler = CoreHandler {
            variable,
            clauses: [clause].into(),
        };
        Ok(Expr::Handle {
            handlers: [handler].into(),
            value,
            on_return: None,
            result: self.ty_of(changed.question)?,
        })
    }

    /// For an `Option` or a `Result`: compares it, and fails with the other error in the arm for
    /// `None` or `Err`.
    fn instead_of_value(
        &mut self,
        changed: Changed,
        ok: TyId,
        error: Option<TyId>,
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(changed.question);
        let compared = self.expr(changed.receiver)?;
        let (present, absent) = match error {
            Some(error) => (
                self.case("Ok", "value", ok, node)?,
                Some(self.variable_for_error(error, node)?),
            ),
            None => (self.case("Some", "value", ok, node)?, None),
        };
        let raise = self.raise_other(changed, absent)?;
        let absent = match absent {
            Some(variable) => self.pattern_for("Err", variable),
            None => self.patterns.alloc(Pattern::Fields {
                variant: Some("None".to_owned()),
                fields: Box::default(),
            }),
        };
        let arm = |pattern, value| asterion_core::Arm {
            pattern,
            condition: None,
            value,
        };
        Ok(Expr::Match {
            value: compared,
            arms: [arm(present.pattern, present.value), arm(absent, raise)].into(),
        })
    }

    fn variable_for_error(
        &mut self,
        error: TyId,
        node: NodeId,
    ) -> Result<asterion_core::VariableId, ErrorReported> {
        let ty = self.ty(Some(error), node)?;
        Ok(self.variable("error".to_owned(), ty))
    }

    /// Fails with the new error, where `error` is the first one if there is one.
    fn raise_other(
        &mut self,
        changed: Changed,
        error: Option<asterion_core::VariableId>,
    ) -> Result<CoreId, ErrorReported> {
        let other = match (changed.change, error) {
            (Change::Replaced(other), _) => self.expr(other)?,
            (Change::Changed(function), Some(error)) => {
                let function = self.expr(function)?;
                let argument = self.expressions.alloc(Expr::Variable(error));
                let effects = self.effects(changed.call)?;
                self.expressions.alloc(Expr::Apply {
                    function,
                    arguments: [argument].into(),
                    effects,
                })
            }
            (Change::Changed(_), None) => {
                let node = self.node(changed.call);
                return Err(self.broken(node, "`map_err` has no error to change"));
            }
        };
        let raise = Expr::Perform {
            operation: "raise".to_owned(),
            types: Box::default(),
            evidence: Box::default(),
            arguments: [other].into(),
            effects: self.effects(changed.question)?,
        };
        Ok(self.expressions.alloc(raise))
    }
}
