//! What the code of a clause does at its end, and what leaves it before that.

use asterion_check::{Ty, TyId};
use asterion_resolve::{ExprId, Primitive, Statement};

use crate::code::effects::answers::{End, Types};
use crate::code::lowering::Lowering;

/// Code in a clause.
#[derive(Default)]
pub(super) struct Inside {
    /// All of it, without the values of its `stop`s.
    pub(super) code: Vec<ExprId>,
    /// The values of its `stop`s, which belong to the code around the `handle`.
    pub(super) stopped: Vec<ExprId>,
}

/// How the code of a clause ends.
#[derive(Debug, Default)]
pub(super) struct Ends {
    pub(super) values: Vec<(ExprId, End)>,
    pub(super) has_stop: bool,
}

impl Lowering<'_, '_> {
    /// Finds the values at the end of the code `id`.
    pub(super) fn ends_of(&self, id: ExprId, ends: &mut Ends) {
        use asterion_resolve::Expr as E;
        match &self.code.body.expressions[id].content {
            E::Block {
                statements,
                value: Some(value),
            } if !self.code.checked.dropped.contains(value) => {
                if self.is_last_step(statements, *value) {
                    ends.values.push((*value, End::Done));
                } else {
                    self.ends_of(*value, ends);
                }
            }
            E::Block { .. } => ends.values.push((id, End::Done)),
            E::Return(value) => match value {
                Some(value) => {
                    ends.values.push((id, End::Value));
                    self.ends_of(*value, ends);
                }
                None => ends.values.push((id, End::Nothing)),
            },
            E::Stop(_) => {
                ends.has_stop = true;
                ends.values.push((id, End::Value));
            }
            E::If {
                then,
                otherwise: Some(otherwise),
                ..
            }
            | E::IfLet {
                then,
                otherwise: Some(otherwise),
                ..
            } if self.has_jump(id) => {
                self.ends_of(*then, ends);
                self.ends_of(*otherwise, ends);
            }
            E::Match { arms, .. } if self.has_jump(id) => {
                for arm in arms {
                    self.ends_of(arm.value, ends);
                }
            }
            _ if self.is_primitive(id, Primitive::Never) && self.failing_end(id).is_empty() => {}
            _ => ends.values.push((id, End::Answer)),
        }
    }

    /// Whether the answer `()` comes after `value`, the last expression of a block, instead of being its value. That
    /// is the same, and shorter where more comes first or the value is made in branches.
    pub(super) fn is_last_step(&self, statements: &[Statement], value: ExprId) -> bool {
        use asterion_resolve::Expr as E;
        let content = &self.code.body.expressions[value].content;
        let is_direct = matches!(content, E::Block { .. } | E::Tuple(_) | E::Literal(_));
        let is_call = matches!(content, E::Call { .. } | E::MethodCall { .. });
        self.is_primitive(value, Primitive::Unit)
            && !is_direct
            && !(is_call && statements.is_empty())
            && self.failing_end(value).is_empty()
            && !self.has_jump(value)
    }

    /// Whether a branch of `id` ends with a `return` or `stop`.
    pub(super) fn has_jump(&self, id: ExprId) -> bool {
        use asterion_resolve::Expr as E;
        match &self.code.body.expressions[id].content {
            E::Return(_) | E::Stop(_) => true,
            E::Block {
                value: Some(value), ..
            } => self.has_jump(*value),
            E::If {
                then,
                otherwise: Some(otherwise),
                ..
            }
            | E::IfLet {
                then,
                otherwise: Some(otherwise),
                ..
            } => self.has_jump(*then) || self.has_jump(*otherwise),
            E::Match { arms, .. } => arms.iter().any(|arm| self.has_jump(arm.value)),
            _ => false,
        }
    }

    pub(super) fn is_stop(&self, id: ExprId) -> bool {
        matches!(
            self.code.body.expressions[id].content,
            asterion_resolve::Expr::Stop(_)
        )
    }

    pub(super) fn is_jump(&self, id: ExprId) -> bool {
        use asterion_resolve::Expr as E;
        matches!(
            self.code.body.expressions[id].content,
            E::Return(_) | E::Stop(_)
        )
    }

    /// The code in the clause that runs when it does: without that of closures and of other clauses.
    pub(super) fn inside(&self, id: ExprId, found: &mut Inside) {
        use asterion_resolve::Expr as E;
        found.code.push(id);
        match &self.code.body.expressions[id].content {
            E::Closure(_) => {}
            E::Stop(value) => found.stopped.extend(value),
            E::Handle {
                value, on_return, ..
            } => {
                self.inside(*value, found);
                if let Some(clause) = on_return {
                    self.inside(clause.value, found);
                }
            }
            _ => {
                for part in asterion_check::parts(self.code.body, id) {
                    self.inside(part, found);
                }
            }
        }
    }

    /// Whether an expression itself fails as the operation of the clause can.
    pub(super) fn fails(&self, id: ExprId, types: Types) -> bool {
        let Some(failure) = types.failure else {
            return false;
        };
        let checked = self.code.checked;
        let row = checked.effects.get(&id).map(|row| checked.types.get(*row));
        let has_it = matches!(row, Some(Ty::Row(row)) if row.effects.contains(&failure));
        has_it && checked.caught.get(&id) != Some(&failure)
    }

    /// The expressions at the end of a clause whose failure is a part of the answer there: `?` and the call before
    /// it, or `Fail.raise`.
    pub(super) fn failing_end(&self, id: ExprId) -> Vec<ExprId> {
        use asterion_resolve::Expr as E;
        let Some(types) = self.answering.types else {
            return Vec::new();
        };
        match &self.code.body.expressions[id].content {
            E::Question(value) if self.fails(id, types) || self.fails(*value, types) => {
                vec![id, *value]
            }
            E::Call { .. } if self.raised(id).is_some() && self.fails(id, types) => vec![id],
            E::Block {
                statements,
                value: Some(value),
            } if statements.is_empty() => self.failing_end(*value),
            E::If {
                then,
                otherwise: Some(otherwise),
                ..
            }
            | E::IfLet {
                then,
                otherwise: Some(otherwise),
                ..
            } => [*then, *otherwise]
                .iter()
                .flat_map(|branch| self.failing_end_of_branch(*branch))
                .collect(),
            E::Match { arms, .. } => arms
                .iter()
                .flat_map(|arm| self.failing_end_of_branch(arm.value))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn failing_end_of_branch(&self, id: ExprId) -> Vec<ExprId> {
        if let asterion_resolve::Expr::Block {
            value: Some(value), ..
        } = &self.code.body.expressions[id].content
        {
            return self.failing_end_of_branch(*value);
        }
        self.failing_end(id)
    }

    /// The failure in `Fail.raise(failure)`.
    pub(super) fn raised(&self, id: ExprId) -> Option<ExprId> {
        let expressions = &self.code.body.expressions;
        if let asterion_resolve::Expr::Call {
            function,
            arguments,
        } = &expressions[id].content
            && let asterion_resolve::Expr::Operation { effect, .. } = expressions[*function].content
            && Some(effect) == self.code.context.fail()
            && let [failure] = &arguments[..]
        {
            return Some(failure.value);
        }
        None
    }

    /// The values at the ends of the branches of `id`.
    pub(super) fn branches_of(&self, id: ExprId) -> Vec<ExprId> {
        use asterion_resolve::Expr as E;
        match &self.code.body.expressions[id].content {
            E::Block {
                value: Some(value), ..
            } => vec![*value],
            E::If {
                then,
                otherwise: Some(otherwise),
                ..
            }
            | E::IfLet {
                then,
                otherwise: Some(otherwise),
                ..
            } => {
                let mut ends = self.last_of(*then);
                ends.extend(self.last_of(*otherwise));
                ends
            }
            E::Match { arms, .. } => arms
                .iter()
                .flat_map(|arm| self.last_of(arm.value))
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn last_of(&self, id: ExprId) -> Vec<ExprId> {
        match &self.code.body.expressions[id].content {
            asterion_resolve::Expr::Block {
                value: Some(value), ..
            } => self.last_of(*value),
            _ => vec![id],
        }
    }

    /// The effects of the code in a clause, without those that it handles itself.
    pub(super) fn row_of(&self, id: ExprId, row: &mut Vec<TyId>) {
        let checked = self.code.checked;
        if let Some(effects) = checked.effects.get(&id)
            && let Ty::Row(effects) = checked.types.get(*effects)
        {
            let caught = checked.caught.get(&id);
            for effect in &effects.effects {
                if Some(effect) != caught && !row.contains(effect) {
                    row.push(*effect);
                }
            }
        }
        let asterion_resolve::Expr::Handle {
            value,
            clauses,
            on_return,
        } = &self.code.body.expressions[id].content
        else {
            if !matches!(
                self.code.body.expressions[id].content,
                asterion_resolve::Expr::Closure(_) | asterion_resolve::Expr::Stop(_)
            ) {
                for part in asterion_check::parts(self.code.body, id) {
                    self.row_of(part, row);
                }
            }
            return;
        };
        let mut inner = Vec::new();
        self.row_of(*value, &mut inner);
        let handled = checked.handled.get(&id);
        inner.retain(|effect| !handled.is_some_and(|handled| handled.contains(effect)));
        for clause in clauses {
            let mut of_clause = Vec::new();
            self.row_of(clause.value, &mut of_clause);
            let own = checked.handled.get(&clause.value);
            let own = own.and_then(|types| types.get(2)).copied();
            inner.extend(of_clause.into_iter().filter(|effect| Some(*effect) != own));
        }
        if let Some(clause) = on_return {
            self.row_of(clause.value, &mut inner);
        }
        for effect in inner {
            if !row.contains(&effect) {
                row.push(effect);
            }
        }
    }

    pub(super) fn is_primitive(&self, id: ExprId, primitive: Primitive) -> bool {
        matches!(self.code.ty(id), Some(Ty::Primitive(ty)) if *ty == primitive)
    }
}
