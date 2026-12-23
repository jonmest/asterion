//! The code of a function, for what its type parameters stand for in a copy of it.

use crate::copies::within::Within;
use crate::traits::Used;
use crate::tree::{Body, Clause, Effects, Expr, ExprId, Handler, Literal};
use crate::ty::{Associated, Fixed, Ty};

impl Within<'_> {
    /// The same code in the other place. `None` if Core cannot say one of its types there.
    pub(super) fn body(&self, body: &Body) -> Option<Body> {
        let mut found = body.clone();
        found.effects = self.ty(&body.effects)?;
        for (id, variable) in body.variables.iter() {
            found.variables[id].ty = self.ty(&variable.ty)?;
        }
        for (id, _) in body.expressions.iter() {
            self.expression(&mut found.expressions[id])?;
        }
        Some(found)
    }

    /// Changes the types and the evidence of an expression, and not what is inside of it.
    fn expression(&self, expression: &mut Expr) -> Option<()> {
        match expression {
            Expr::Call { used, effects, .. } => {
                *used = self.used(used)?;
                self.effects(effects)?;
            }
            Expr::Function(used) => *used = self.used(used)?,
            Expr::Apply { effects, .. } | Expr::BuiltIn { effects, .. } => self.effects(effects)?,
            Expr::Perform {
                types,
                evidence,
                effects,
                ..
            } => {
                *types = self.types(types)?;
                *evidence = self.all_evidence(evidence)?;
                self.effects(effects)?;
            }
            Expr::Closure { effects: ty, .. }
            | Expr::Create { ty, .. }
            | Expr::Array { ty, .. }
            | Expr::List { ty, .. }
            | Expr::Wrap { ty, .. }
            | Expr::Compare { ty, .. }
            | Expr::Text { ty, .. } => *ty = self.ty(ty)?,
            Expr::Handle {
                handlers, result, ..
            } => {
                *result = self.ty(result)?;
                for handler in handlers {
                    self.handler(handler)?;
                }
            }
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Block { .. }
            | Expr::Match { .. }
            | Expr::Value(_)
            | Expr::Tuple(_)
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Not(_)
            | Expr::Join(_)
            | Expr::Resume(_)
            | Expr::Defer { .. }
            | Expr::Try { .. }
            | Expr::Assign { .. }
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Return(_)
            | Expr::Panic(_) => {}
        }
        Some(())
    }

    fn effects(&self, effects: &mut Effects) -> Option<()> {
        effects.row = self.ty(&effects.row)?;
        Some(())
    }

    fn handler(&self, handler: &mut Handler) -> Option<()> {
        for clause in &mut handler.clauses {
            let Clause {
                evidence, fixed, ..
            } = clause;
            for position in evidence.iter_mut() {
                *position = self.moved(*position)?;
            }
            *fixed = self.fixed(fixed)?.into();
        }
        Some(())
    }

    /// The types that bounds fix, without those of type parameters that are known in the copy.
    pub(super) fn fixed(&self, all: &[Fixed]) -> Option<Vec<Fixed>> {
        let left = all
            .iter()
            .filter(|fixed| !self.names.contains(&fixed.of.of));
        let fixed = left.map(|fixed| {
            Some(Fixed {
                of: Associated { ..fixed.of.clone() },
                ty: self.ty(&fixed.ty)?,
            })
        });
        fixed.collect()
    }
}

/// What an expression that uses a function should be instead.
pub(super) enum Change {
    /// The same with another function.
    Used { id: ExprId, used: Used },
    /// A number.
    Literal { id: ExprId, literal: Literal },
}

/// Changes the functions that a body uses.
pub(super) fn apply(body: &mut Body, changes: Vec<Change>) {
    for change in changes {
        match change {
            Change::Used { id, used: other } => {
                if let Expr::Call { used, .. } | Expr::Function(used) = &mut body.expressions[id] {
                    *used = other;
                }
            }
            Change::Literal { id, literal } => body.expressions[id] = Expr::Literal(literal),
        }
    }
}

/// Whether a type is one of those that Core compares and calculates with itself.
pub(super) fn is_plain(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::String | Ty::Unit
    )
}
