//! Whether the functions that a call gets can fail, as far as their code says it before it is
//! checked. What the call gives depends on it (EFF-19), and the code in a block after the call needs
//! to know what is expected of it.

use asterion_resolve::{ClosureForm, Expr, ExprId, Primitive, SignatureKind, TypeRef};

use crate::checker::Checker;
use crate::code::calls::{Call, Callable};
use crate::code::effects::tasks::tree;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::VariableKind;

impl Checker<'_, '_> {
    /// Whether one of the functions that a call gets fails: with a `?`, or with `Fail.raise`. `None`
    /// if one of them is not written there, or calls something that never gives a value.
    pub(crate) fn arguments_fail(&self, call: &Call<'_>, callable: &Callable) -> Option<bool> {
        let mut needed = 0;
        for parameter in &callable.parameters {
            let Ty::Function(function) = self.unifier.get(*parameter) else {
                continue;
            };
            // Code in a task fails through the `Scope[E]` that starts it.
            if function
                .parameters
                .iter()
                .any(|ty| self.brings_effects(*ty))
            {
                return None;
            }
            needed += 1;
        }
        if needed == 0 {
            return None;
        }
        let mut bodies = Vec::new();
        for argument in call.arguments {
            let content = &self.body.expressions[argument.value].content;
            if let Expr::Closure(closure) = content {
                bodies.push(closure.value);
            } else if matches!(content, Expr::Constructor(_)) && needed > 0 {
                // `map_err(NotFound)`: a variant only holds its values.
                needed -= 1;
            }
        }
        if bodies.len() != needed {
            return None;
        }
        self.fail_in(bodies)
    }

    /// Whether the type of a value has effects in it, as `Scope[E]` has.
    fn brings_effects(&self, ty: TyId) -> bool {
        let Ty::Named(_, inside) = self.unifier.get(ty) else {
            return false;
        };
        inside.iter().any(|ty| {
            matches!(self.unifier.get(*ty), Ty::Row(_))
                || self.unifier.kind(*ty) == Some(VariableKind::Row)
        })
    }

    /// Whether this code fails, without what is in other closures, whose failures are those of the
    /// calls that get them.
    fn fail_in(&self, mut open: Vec<ExprId>) -> Option<bool> {
        let mut is_known = true;
        while let Some(id) = open.pop() {
            let content = &self.body.expressions[id].content;
            if let Expr::Closure(closure) = content {
                if closure.form == ClosureForm::With {
                    open.push(closure.value);
                }
                continue;
            }
            let called = if let Expr::Call { function, .. } = content {
                Some(*function)
            } else {
                None
            };
            if matches!(content, Expr::Question(_)) || called.is_some_and(|it| self.is_raise(it)) {
                return Some(true);
            }
            // The clauses of a `handle` can catch the failure.
            is_known &= !matches!(content, Expr::Handle { .. })
                && !called.is_some_and(|function| self.never_gives(function));
            open.extend(tree::parts(self.body, id));
        }
        is_known.then_some(false)
    }

    fn is_raise(&self, function: ExprId) -> bool {
        matches!(self.body.expressions[function].content, Expr::Operation { effect, .. }
            if Some(effect) == self.context.fail())
    }

    /// Whether this is the name of a function whose result is `Never`.
    fn never_gives(&self, function: ExprId) -> bool {
        let Expr::Function(item) = self.body.expressions[function].content else {
            return false;
        };
        let Some(signature) = (self.context.signatures)(item) else {
            return false;
        };
        let SignatureKind::Function(declared) = &signature.kind else {
            return false;
        };
        signature.types[declared.result].content == TypeRef::Primitive(Primitive::Never)
    }
}
