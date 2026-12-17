//! Comparing effects (EFF-07, EFF-09).
//!
//! Effects that are not all known end in a variable. It can only get more effects, and stands for
//! none if nothing needs any.

use asterion_diag::ErrorReported;
use asterion_span::UnorderedMap;

use crate::types::limits::TYPE_DEPTH;
use crate::types::ty::{Row, Ty, TyId, Types};
use crate::types::unify::{Comparison, Mismatch, Origin, Unifier, VariableId, VariableKind};

/// What is known about some effects.
#[derive(Debug, Clone, Default)]
pub(crate) struct Effects {
    /// Effects, and type parameters that stand for others.
    pub(crate) known: Vec<TyId>,
    /// The variable for more effects.
    pub(crate) rest: Option<VariableId>,
    /// Some effects are not known because of an error.
    pub(crate) error: Option<ErrorReported>,
}

/// Effects that should be a part of others.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Inclusion<'effects> {
    pub(crate) from: TyId,
    /// Effects of `from` that do not matter.
    pub(crate) except: &'effects [TyId],
    pub(crate) to: TyId,
    pub(crate) when: When,
}

/// When effects are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum When {
    /// More can be found out about the types.
    Early,
    /// Everything else is known.
    Last,
}

/// What has to happen before effects can be compared completely.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Waiting {
    /// Nothing. They were compared.
    #[default]
    No,
    /// There can be more effects later.
    ForMore,
    /// An effect could be equal to several others.
    ForTypes,
}

/// The result of an [`Inclusion`].
#[derive(Debug, Default)]
pub(crate) struct Included {
    /// The effects that do not fit.
    pub(crate) missing: Vec<TyId>,
    pub(crate) waiting: Waiting,
}

impl Unifier {
    pub(super) fn is_row(&self, ty: TyId) -> bool {
        matches!(self.get(ty), Ty::Row(_)) || self.kind(ty) == Some(VariableKind::Row)
    }

    pub(crate) fn effects(&self, ty: TyId) -> Effects {
        let mut effects = Effects::default();
        let mut next = Some(ty);
        while let Some(ty) = next {
            next = None;
            match self.get(ty) {
                Ty::Row(row) => {
                    effects.known.extend(&row.effects);
                    next = row.rest;
                }
                Ty::Variable(variable) => effects.rest = Some(*variable),
                Ty::Error(error) => effects.error = Some(*error),
                Ty::Primitive(_)
                | Ty::Array(_)
                | Ty::Named(..)
                | Ty::Param(_)
                | Ty::Associated(_)
                | Ty::Tuple(_)
                | Ty::Function(_)
                | Ty::Effect(..) => {}
            }
        }
        effects
    }

    pub(super) fn equal_rows(
        &mut self,
        left: TyId,
        right: TyId,
        depth: usize,
    ) -> Result<(), Mismatch> {
        let is_possible = |ty| self.is_row(ty) || matches!(self.get(ty), Ty::Error(_));
        if !is_possible(left) || !is_possible(right) {
            return Err(Mismatch::Different);
        }
        let (left, right) = (self.effects(left), self.effects(right));
        if let Some(error) = left.error.or(right.error) {
            let error = self.types.error(error);
            for variable in [left.rest, right.rest].into_iter().flatten() {
                self.bind(variable, error);
            }
            return Ok(());
        }
        let only_left = self.only_in(&left, &right, depth)?;
        let only_right = self.only_in(&right, &left, depth)?;
        match (left.rest, right.rest) {
            (None, None) if only_left.is_empty() && only_right.is_empty() => Ok(()),
            (Some(rest), None) if only_left.is_empty() => self.extend(rest, only_right, None),
            (None, Some(rest)) if only_right.is_empty() => self.extend(rest, only_left, None),
            (None | Some(_), None) | (None, Some(_)) => Err(Mismatch::Different),
            (Some(rest), Some(other)) if rest == other => {
                let both: Vec<_> = only_left.into_iter().chain(only_right).collect();
                if both.is_empty() {
                    return Ok(());
                }
                let more = self.more_effects(rest);
                self.extend(rest, both, Some(more))
            }
            (Some(rest), Some(other)) => {
                let more = self.more_effects(rest);
                self.extend(rest, only_right, Some(more))?;
                self.extend(other, only_left, Some(more))
            }
        }
    }

    /// The effects of `one` that `other` does not have.
    fn only_in(
        &mut self,
        one: &Effects,
        other: &Effects,
        depth: usize,
    ) -> Result<Vec<TyId>, Mismatch> {
        let mut missing = Vec::new();
        for effect in &one.known {
            self.step(depth)?;
            match self.best(*effect, &other.known) {
                Found::Equal => {}
                Found::Possible(first, _) => self.equal(*effect, first, depth + 1)?,
                Found::Nothing => missing.push(*effect),
            }
        }
        Ok(missing)
    }

    /// Looks for an effect among others.
    fn best(&mut self, effect: TyId, others: &[TyId]) -> Found {
        let mut found = Found::Nothing;
        for other in others {
            match self.compare(effect, *other) {
                Comparison::Equal => return Found::Equal,
                Comparison::Possible => {
                    found = match found {
                        Found::Possible(first, _) => Found::Possible(first, Number::Several),
                        Found::Equal | Found::Nothing => Found::Possible(*other, Number::One),
                    }
                }
                Comparison::Different => {}
            }
        }
        found
    }

    fn more_effects(&mut self, like: VariableId) -> TyId {
        let node = self.variables[like].node;
        self.variable(VariableKind::Row, Origin::Effects, node)
    }

    fn extend(
        &mut self,
        variable: VariableId,
        effects: Vec<TyId>,
        rest: Option<TyId>,
    ) -> Result<(), Mismatch> {
        let effects = effects.into();
        let row = self.types.add(Ty::Row(Row { effects, rest }));
        self.assign_any(variable, row)
    }

    /// Adds effects to others, as far as that is possible. What is found out stays, even if some
    /// effects do not fit.
    pub(crate) fn include(&mut self, inclusion: Inclusion<'_>) -> Result<Included, Mismatch> {
        let Inclusion {
            from, except, to, ..
        } = inclusion;
        let mut included = Included::default();
        let from = self.effects(from);
        for effect in from.known {
            let is_exception = |other: &TyId| self.compare(effect, *other) == Comparison::Equal;
            if except.iter().any(is_exception) {
                continue;
            }
            self.step(0)?;
            let target = self.effects(to);
            if target.error.is_some() {
                return Ok(Included::default());
            }
            match (self.best(effect, &target.known), target.rest) {
                (Found::Equal, _) => {}
                (Found::Possible(only, Number::One), None) => {
                    self.unify(effect, only)?;
                }
                (Found::Possible(first, Number::One), Some(_)) if inclusion.when == When::Last => {
                    self.unify(effect, first)?;
                }
                (Found::Possible(..), _) => included.waiting = Waiting::ForTypes,
                (Found::Nothing, Some(rest)) => {
                    let more = self.more_effects(rest);
                    self.extend(rest, vec![effect], Some(more))?;
                }
                (Found::Nothing, None) => included.missing.push(effect),
            }
        }
        let target = self.effects(to);
        // The same variable gets the same effects.
        let is_open = from.rest.is_some() && from.rest != target.rest;
        if is_open && included.waiting == Waiting::No {
            included.waiting = Waiting::ForMore;
        }
        Ok(included)
    }

    pub(super) fn finish_row(
        &self,
        row: TyId,
        target: &mut Types,
        done: &mut UnorderedMap<TyId, TyId>,
        depth: usize,
    ) -> Result<TyId, Mismatch> {
        if depth > TYPE_DEPTH {
            return Err(Mismatch::TooLarge);
        }
        let effects = self.effects(row);
        if let Some(error) = effects.error {
            return Ok(target.error(error));
        }
        let mut known = Vec::new();
        for effect in effects.known {
            known.push(self.finish(effect, target, done, depth + 1)?);
        }
        Ok(target.add(Ty::Row(Row::sorted(known))))
    }
}

/// Where an effect is among others.
#[derive(Debug, Clone, Copy)]
enum Found {
    Equal,
    /// It can be equal to this one, and perhaps to others.
    Possible(TyId, Number),
    Nothing,
}

#[derive(Debug, Clone, Copy)]
enum Number {
    One,
    Several,
}

impl Row {
    /// Each effect once and always in the same order, so that equal effects are equal types.
    pub(crate) fn sorted(mut effects: Vec<TyId>) -> Self {
        effects.sort_by_key(|effect| effect.position());
        effects.dedup();
        Self {
            effects: effects.into(),
            rest: None,
        }
    }
}
