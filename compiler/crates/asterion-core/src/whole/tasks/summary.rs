//! What a function does with effects and tasks, for whoever calls it.

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::traits::Used;
use crate::tree::{Function, Program};
use crate::ty::Ty;

/// What a function does with effects and tasks. Its types are written with its type parameters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Summary {
    /// The effects that its tasks use and that it does not handle.
    pub(super) effects: Vec<Ty>,
    /// The parameters that it calls under a `handle` that does something after `resume`.
    pub(super) under: Vec<Under>,
}

/// A parameter that is called under such a `handle`, which takes this effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Under {
    pub(super) parameter: usize,
    pub(super) effect: Ty,
}

impl Summary {
    /// The same for a call that gives the function these types.
    pub(super) fn of_call(&self, function: &Function, used: &Used) -> Self {
        let replaced = |ty: &Ty| ty.with_types(&function.type_parameters, &used.types);
        let effects = self
            .effects
            .iter()
            .flat_map(|effect| single(&replaced(effect)));
        let under = self.under.iter().flat_map(|under| {
            let effects = single(&replaced(&under.effect)).into_iter();
            effects.map(|effect| Under {
                parameter: under.parameter,
                effect,
            })
        });
        Self {
            effects: effects.collect(),
            under: under.collect(),
        }
    }

    pub(super) fn add_effect(&mut self, effect: &Ty) {
        if !self.effects.contains(effect) {
            self.effects.push(effect.clone());
        }
    }

    pub(super) fn add_under(&mut self, parameter: usize, effect: &Ty) {
        let effect = effect.clone();
        let under = Under { parameter, effect };
        if !self.under.contains(&under) {
            self.under.push(under);
        }
    }
}

/// What is known about the functions of a program.
pub(super) struct Known<'program> {
    functions: UnorderedMap<ItemId, &'program Function>,
    /// The functions of implementations, by the function of the trait.
    members: UnorderedMap<ItemId, Vec<ItemId>>,
    /// The functions of traits that are implemented for functions, which call a value that is not known.
    for_functions: UnorderedSet<ItemId>,
    pub(super) summaries: UnorderedMap<ItemId, Summary>,
    async_effect: Option<ItemId>,
}

impl<'program> Known<'program> {
    pub(super) fn new(program: &'program Program, async_effect: Option<ItemId>) -> Self {
        let mut functions = UnorderedMap::default();
        for function in &program.functions {
            functions.insert(function.id, function);
        }
        let mut members: UnorderedMap<ItemId, Vec<ItemId>> = UnorderedMap::default();
        let mut for_functions = UnorderedSet::default();
        for implementation in &program.implementations {
            let is_for_functions = matches!(implementation.target, Ty::Function { .. });
            for member in &implementation.functions {
                members.or_default(member.wanted).push(member.used.function);
                if is_for_functions {
                    for_functions.insert(member.wanted);
                }
            }
        }
        Self {
            functions,
            members,
            for_functions,
            summaries: UnorderedMap::default(),
            async_effect,
        }
    }

    pub(super) fn function(&self, item: ItemId) -> Option<&'program Function> {
        self.functions.get(&item).copied()
    }

    /// The functions of implementations for a function of a trait.
    pub(super) fn members(&self, item: ItemId) -> &[ItemId] {
        self.members.get(&item).map_or(&[], Vec::as_slice)
    }

    /// Whether a call may call a function that somebody passed as a value of an unknown type.
    pub(super) fn calls_unknown(&self, used: &Used) -> bool {
        used.member.is_some() && self.for_functions.contains(&used.function)
    }

    pub(super) fn is_async(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Effect { id, .. } if Some(*id) == self.async_effect)
    }

    /// What a called function does. One of a trait does what each of its implementations does, as far as
    /// that has no type parameters.
    pub(super) fn of_call(&self, used: &Used) -> Summary {
        if used.member.is_none() {
            let function = self.functions.get(&used.function);
            let summary = self.summaries.get(&used.function);
            return match (function, summary) {
                (Some(function), Some(summary)) => summary.of_call(function, used),
                _ => Summary::default(),
            };
        }
        let mut all = Summary::default();
        for member in self.members.get(&used.function).into_iter().flatten() {
            let effects = self
                .summaries
                .get(member)
                .map(|summary| summary.effects.iter());
            for effect in effects.into_iter().flatten() {
                if let Ty::Effect { .. } = effect {
                    all.add_effect(effect);
                }
            }
        }
        all
    }
}

/// The orders in which the summaries of all functions are made again until none changes. Each follows the calls one
/// function further at least, and all of a chain of them if the called functions come first. So every other order is
/// backwards, and there are more than the longest chain can need. Only functions that call themselves with larger and
/// larger types would need more (ARC-20).
pub(super) fn orders<T>(all: &[T]) -> impl Iterator<Item = Vec<&T>> {
    (0..all.len().saturating_add(2)).map(|round| {
        let mut order: Vec<&T> = all.iter().collect();
        if round % 2 == 1 {
            order.reverse();
        }
        order
    })
}

/// The effects in a row, which can have other rows in it after a type parameter was replaced.
pub(super) fn single(row: &Ty) -> Vec<Ty> {
    if let Ty::Row(effects) = row {
        effects.iter().flat_map(single).collect()
    } else {
        vec![row.clone()]
    }
}
