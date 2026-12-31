//! Comparing effects (EFF-07, EFF-09).
//!
//! Effects that are not all known end in a variable. It can only get more effects, and stands for
//! none if nothing needs any.

use asterion_diag::ErrorReported;
use asterion_span::{Symbol, UnorderedMap};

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
    /// Two effects could be the same one, once their numbers have a type.
    ForNumbers,
}

/// The result of an [`Inclusion`].
#[derive(Debug, Default)]
pub(crate) struct Included {
    /// The effects that do not fit.
    pub(crate) missing: Vec<TyId>,
    pub(crate) waiting: Waiting,
    /// Two effects that could each be the same one of the other effects, while the other one goes
    /// on with the rest (EFF-07). Nothing was decided.
    pub(crate) unclear: Option<Unclear>,
}

/// The type parameter `name` of the function `of`, where `of` is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UsedParameter {
    pub(crate) name: Symbol,
    pub(crate) of: Symbol,
}

/// Two effects of a row that fit one effect of another row equally well, as `Fail[String]` and
/// `Fail[i32]` fit `Fail[X]` in `Fail[X], E`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Unclear {
    pub(crate) first: TyId,
    pub(crate) second: TyId,
    /// The effect that both fit.
    pub(crate) target: TyId,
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
                | Ty::Effect(..)
                | Ty::Shared(_) => {}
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
        let (left_row, right_row) = (left, right);
        let (left, right) = (self.effects(left), self.effects(right));
        if let Some(error) = left.error.or(right.error) {
            let error = self.types.error(error);
            for variable in [left.rest, right.rest].into_iter().flatten() {
                self.bind(variable, error);
            }
            return Ok(());
        }
        let whole = [left_row, right_row];
        let only_left = self.only_in(&left, &right, Trying { whole, depth })?;
        let only_right = self.only_in(&right, &left, Trying { whole, depth })?;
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
        trying: Trying,
    ) -> Result<Vec<TyId>, Mismatch> {
        let depth = trying.depth;
        let mut missing = Vec::new();
        for effect in &one.known {
            self.step(depth)?;
            match self.best(*effect, &other.known) {
                Found::Equal => {}
                Found::Possible(only, Number::One) => {
                    let is_open = other.rest.is_some();
                    if is_open
                        && self
                            .rival(*effect, only, &one.known, &other.known)
                            .is_some()
                    {
                        return Err(Mismatch::Unclear);
                    }
                    self.equal(*effect, only, depth + 1)?;
                }
                Found::Possible(_, Number::Several) => {
                    self.choose(*effect, &other.known, trying)?;
                }
                Found::Nothing => missing.push(*effect),
            }
        }
        Ok(missing)
    }

    /// Makes `effect` equal to the one of `others` with which the two rows can be equal. A row
    /// has no order, so every one is tried: `Fail[A], Fail[B]` is `Fail[i32], Fail[String]` in
    /// two ways, and then nothing says which one is meant.
    fn choose(&mut self, effect: TyId, others: &[TyId], trying: Trying) -> Result<(), Mismatch> {
        let Trying {
            whole: [left, right],
            depth,
        } = trying;
        let mut fitting = None;
        for other in others {
            self.step(depth)?;
            let before = self.changes();
            let with_it = self.equal(effect, *other, depth + 1);
            let result = with_it.and_then(|()| self.equal_rows(left, right, depth + 1));
            self.undo(before);
            match (result, fitting) {
                (Err(Mismatch::TooLarge), _) => return Err(Mismatch::TooLarge),
                (Err(Mismatch::Unclear), _) | (Ok(()), Some(_)) => return Err(Mismatch::Unclear),
                (Err(Mismatch::Different | Mismatch::Endless), _) => {}
                (Ok(()), None) => fitting = Some(*other),
            }
        }
        self.equal(effect, fitting.ok_or(Mismatch::Different)?, depth + 1)
    }

    /// Another effect of `all` than `effect` that could be `target` as well, and is not already
    /// one of `taken`. With a variable for more effects beside `target`, either one could then be
    /// `target` while the other is among the more effects, and nothing says which (EFF-07).
    fn rival(&mut self, effect: TyId, target: TyId, all: &[TyId], taken: &[TyId]) -> Option<TyId> {
        for other in all {
            if self.compare(*other, effect) == Comparison::Equal
                || self.compare(*other, target) != Comparison::Possible
            {
                continue;
            }
            let is_taken = |known: &TyId| self.compare(*other, *known) == Comparison::Equal;
            if !taken.iter().any(is_taken) {
                return Some(*other);
            }
        }
        None
    }

    /// Whether a number in these types has no type yet, as in `Fail.raise(6)`.
    fn has_open_numbers(&self, types: &[TyId]) -> bool {
        let mut variables = types.iter().flat_map(|ty| self.variables_in(*ty));
        variables.any(|variable| {
            matches!(
                self.kind(variable),
                Some(VariableKind::Integer | VariableKind::Float)
            )
        })
    }

    /// Whether nothing tells the effects of `others` apart that `effect` could be: they are failures
    /// whose types are type parameters that are all used in the same way (EFF-51).
    fn are_alike(&mut self, effect: TyId, others: &[TyId]) -> bool {
        let mut group = None;
        for other in others {
            if self.compare(effect, *other) != Comparison::Possible {
                continue;
            }
            let Some(own) = self.like(*other) else {
                return false;
            };
            if *group.get_or_insert(own) != own {
                return false;
            }
        }
        group.is_some()
    }

    /// The type parameter that stands for all that are used like the one in an effect, and the
    /// function that declares it.
    pub(crate) fn like(&self, effect: TyId) -> Option<UsedParameter> {
        let Ty::Effect(_, arguments) = self.get(effect) else {
            return None;
        };
        let [only] = arguments[..] else { return None };
        let Ty::Variable(variable) = self.get(only) else {
            return None;
        };
        if let Origin::OfEffect { of, like, .. } = self.variables[*variable].origin {
            return like.map(|name| UsedParameter { name, of });
        }
        None
    }

    /// The effects that are not among `except`.
    fn without(&mut self, effects: &[TyId], except: &[TyId]) -> Vec<TyId> {
        let mut left = Vec::new();
        for effect in effects {
            let is_exception = |other: &TyId| self.compare(*effect, *other) == Comparison::Equal;
            if !except.iter().any(is_exception) {
                left.push(*effect);
            }
        }
        left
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

    /// The first type parameter of a used function that a variable in `ty` stands for.
    pub(crate) fn parameter_in(&self, ty: TyId) -> Option<UsedParameter> {
        for variable in self.variables_in(ty) {
            if let Ty::Variable(id) = self.get(variable)
                && let Origin::Generic { name, of } | Origin::OfEffect { name, of, .. } =
                    self.variables[*id].origin
            {
                return Some(UsedParameter { name, of });
            }
        }
        None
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
        for effect in from.known.iter().copied() {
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
                    let others = self.without(&from.known, except);
                    match self.rival(effect, first, &others, &target.known) {
                        None => self.unify(effect, first)?,
                        Some(second) if self.has_open_numbers(&[effect, second]) => {
                            included.waiting = Waiting::ForNumbers;
                        }
                        Some(second) => {
                            included.unclear = Some(Unclear {
                                first: effect,
                                second,
                                target: first,
                            });
                            return Ok(included);
                        }
                    }
                }
                (Found::Possible(first, Number::Several), _)
                    if inclusion.when == When::Last && self.are_alike(effect, &target.known) =>
                {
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
            if self.is_checked && matches!(self.get(effect), Ty::Shared(_)) {
                continue;
            }
            known.push(self.finish(effect, target, done, depth + 1)?);
        }
        Ok(target.add(Ty::Row(Row::sorted(known))))
    }
}

/// Two rows that are being made equal, and how deep inside of types they are.
#[derive(Debug, Clone, Copy)]
struct Trying {
    whole: [TyId; 2],
    depth: usize,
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
