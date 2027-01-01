//! Operations such as `Store.load`, and which version of an effect is meant.

use asterion_diag::ErrorReported;
use asterion_resolve::{ExprId, FunctionSignature, Signature};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::Callable;
use crate::code::effects::generics;
use crate::code::effects::scopes::{Limit, Performed, Scope};
use crate::found::OperationUse;
use crate::traits::named;
use crate::types::parameters;
use crate::types::rows::Effects;
use crate::types::ty::{Row, Ty, TyId};
use crate::types::unify::{Comparison, VariableId};
use crate::types::written;
use crate::types::written::{FunctionTypes, WithBounds, Written};

/// An effect that code around a call handles.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Handled {
    pub(crate) effect: ItemId,
    /// The effect with its type arguments, if they are known.
    pub(crate) version: Option<TyId>,
}

/// The effects of a call whose closures are being checked. The variable for more effects of `row`
/// stands for effects among those of the first `scopes` scopes.
pub(crate) struct Within {
    row: TyId,
    scopes: usize,
    failures: Destination,
}

/// Where a failure of a closure ends up that is an argument of a call.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Destination {
    /// In the code around the call.
    Around,
    /// In the `Result` that the call gives, which has the error of this one if it is known (EFF-19).
    Result(Option<TyId>),
    /// In either one: the `Result` that a call with a `?` gives keeps this one, if the call has it
    /// (EFF-50).
    Either(TyId),
}

/// Which version of an effect some code has, such as `State[i32]`.
pub(crate) enum Version {
    Found(TyId),
    /// It does not have the effect.
    Missing,
    /// It has at least these two.
    Several(TyId, TyId),
    /// Some effects are not known because of an error.
    Unknown,
}

impl Checker<'_, '_> {
    /// `Store.load`
    // [EFF-03]
    pub(crate) fn operation(
        &mut self,
        id: ExprId,
        effect: ItemId,
        name: Symbol,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        let Some(declared) = self.context.effect(effect) else {
            let error = self.broken(node, "an effect has no declaration");
            return Err(self.poison(error));
        };
        if parameters::has_row_parameters_in(declared.signature, &self.context) {
            let message = written::effect_with_row(&self.text(effect.name));
            return Err(self.fail(SpecRule::EFF_38, node, message));
        }
        let arguments = self.effect_arguments(effect, declared.signature, node);
        let mut operations = declared.operations.iter();
        let Some(operation) = operations.find(|operation| operation.name == name) else {
            let error = self.broken(node, "an operation has no declaration");
            return Err(self.poison(error));
        };
        let all = self.operation_arguments(effect, operation, &arguments);
        let types = self.operation_types(effect, &operation.function, &all);
        // `I.Item`, and `I: Iter[Item = i32]` (TYP-34).
        let types = types.change(|ty| self.simplify(ty, node));
        // What follows from a mistake in the operation is not one of its callers.
        self.note_failed(self.error_in_types(&types));
        if !operation.generics.is_empty() {
            let own = generics::only_bounds_of(declared.signature, operation);
            self.fix_types(&own, &all, node);
            let first = generics::first_of(declared.signature, name);
            self.found.operations.push(OperationUse {
                id,
                effect,
                name,
                arguments: all,
                first,
                evidence: Box::default(),
                node,
            });
        }
        let own = self.unifier.types.add(Ty::Effect(effect, arguments));
        let Effects { known, error, .. } = self.unifier.effects(types.row);
        if let Some(error) = error {
            return Err(self.poison(error));
        }
        let effects = known.into_iter().chain([own]).collect();
        let parameters = operation.function.parameters.iter();
        let is_failure = self.context.fail() == Some(effect);
        Ok(Callable {
            item: None,
            // "This can fail" says more than "`raise` can fail".
            name: (!is_failure).then_some(name),
            parameters: types.parameters,
            local: types.local,
            names: Some(parameters.map(|parameter| parameter.name).collect()),
            defaults: Box::default(),
            result: types.result,
            row: self.unifier.types.add(Ty::Row(Row::sorted(effects))),
        })
    }

    /// The type arguments of an effect whose operation is called.
    fn effect_arguments(
        &mut self,
        effect: ItemId,
        signature: &Signature,
        node: NodeId,
    ) -> Box<[TyId]> {
        if let Some(arguments) = self.only_version(effect) {
            // A version that is known comes from a row where its bounds are checked (TYP-20).
            return arguments;
        }
        let arguments = self.fresh(signature, effect.name, node);
        if named::has_bounds(effect, &self.context) {
            self.found.named.push(WithBounds {
                item: effect,
                arguments: arguments.clone(),
                node,
            });
        }
        arguments
    }

    /// The types of an operation of an effect with these type arguments.
    pub(crate) fn operation_types(
        &mut self,
        effect: ItemId,
        operation: &FunctionSignature,
        arguments: &[TyId],
    ) -> FunctionTypes {
        let signature = self.context.effect(effect).map(|effect| effect.signature);
        let signature = signature.unwrap_or(self.signature);
        let all = generics::all_generics(signature);
        let source = generics::source(signature, &all, arguments);
        Written::silent(self.context, effect, &mut self.unifier.types, |written| {
            written::function_types(written, operation, source)
        })
    }

    /// A mistake in the types of the parameters or of the result of an operation.
    fn error_in_types(&self, types: &FunctionTypes) -> Option<ErrorReported> {
        let mut parts = types.parameters.iter().chain([&types.result]);
        parts.find_map(|ty| self.unifier.error_in(*ty))
    }

    /// The type arguments of an effect, if the code here can only have one version of it.
    fn only_version(&mut self, effect: ItemId) -> Option<Box<[TyId]>> {
        let only = self.only_effect(effect)?;
        if let Ty::Effect(_, arguments) = self.unifier.get(only) {
            return Some(arguments.clone());
        }
        None
    }

    /// The version of an effect that the code here can have, if it can have only one.
    pub(crate) fn only_effect(&mut self, effect: ItemId) -> Option<TyId> {
        let versions = self.versions_here(effect)?;
        let first = versions.first().copied()?;
        let is_same = |other: TyId| self.unifier.compare(first, other) == Comparison::Equal;
        versions.into_iter().all(is_same).then_some(first)
    }

    /// The versions of an effect that the code here can have, or `None` if they are not all known
    /// (EFF-03, TYP-40).
    pub(crate) fn versions_here(&self, effect: ItemId) -> Option<Vec<TyId>> {
        let mut versions = Vec::new();
        let mut end = self.scopes.len();
        while let Some(index) = end.checked_sub(1) {
            end = index;
            match self.scopes.get(index)? {
                Scope::Handler {
                    handled, is_clause, ..
                } => {
                    let handled = handled.iter().filter(|handled| handled.effect == effect);
                    for handled in handled {
                        versions.push(handled.version?);
                    }
                    if *is_clause && self.context.fail() == Some(effect) {
                        return Some(versions);
                    }
                }
                Scope::Function { row, limit, .. } => {
                    let effects = self.unifier.effects(*row);
                    if effects.error.is_some() {
                        return None;
                    }
                    let is_version = |ty: &TyId| self.is_version(*ty, effect);
                    versions.extend(effects.known.into_iter().filter(is_version));
                    if matches!(limit, Limit::Test | Limit::Main) {
                        // A test can only fail besides (MOD-23). `main` can have effects of the
                        // system as well, which have only one version (PRG-78).
                        return (self.context.fail() != Some(effect)).then_some(versions);
                    }
                    let Some(rest) = effects.rest else {
                        return Some(versions);
                    };
                    let within = self.call_around(rest, index)?;
                    let is_failure = self.context.fail() == Some(effect);
                    if let Destination::Result(wanted) = within.failures
                        && is_failure
                    {
                        versions.push(wanted?);
                        return Some(versions);
                    }
                    if let Destination::Either(kept) = within.failures
                        && is_failure
                    {
                        versions.push(kept);
                    }
                    end = within.scopes;
                }
            }
        }
        None
    }

    /// For the variable for more effects of a closure that is an argument, the call that gets it.
    fn call_around(&self, rest: VariableId, below: usize) -> Option<&Within> {
        let rows = self.within.iter().rev();
        let mut rows = rows.filter(|within| within.scopes <= below);
        rows.find(|within| self.unifier.effects(within.row).rest == Some(rest))
    }

    /// Makes the failure of a call the one that the code here can have, if it can have only one, so that the
    /// code in the closures knows its type. Then the effects that the variable for more effects of the call
    /// stands for are known to be among those that the code here can have, which says which type a variant in
    /// `Fail.raise(Empty)` belongs to (TYP-40). What does not fit is reported when the effects of the call are
    /// added to those of the code here.
    pub(crate) fn decide_effects(&mut self, row: TyId, failures: Destination) {
        let effects = self.unifier.effects(row);
        for effect in effects.known {
            let Ty::Effect(item, _) = *self.unifier.get(effect) else {
                continue;
            };
            if self.context.fail() != Some(item) {
                continue;
            }
            let only = match failures {
                Destination::Result(wanted) => wanted,
                Destination::Either(kept) => {
                    let only = self.only_effect(item);
                    only.filter(|only| self.unifier.compare(*only, kept) == Comparison::Equal)
                }
                Destination::Around => self.only_effect(item),
            };
            if let Some(only) = only
                && self.unifier.compare(effect, only) == Comparison::Possible
            {
                // They can be the same.
                let _fits = self.unifier.unify(effect, only);
            }
        }
        if effects.rest.is_some() {
            self.within.push(Within {
                row,
                scopes: self.scopes.len(),
                failures,
            });
        }
    }

    fn is_version(&self, ty: TyId, effect: ItemId) -> bool {
        matches!(self.unifier.get(ty), Ty::Effect(item, _) if *item == effect)
    }

    /// Finds the version of an effect that a handler catches. `wanted` is the one that is written
    /// down.
    // [EFF-30]
    pub(crate) fn version(&mut self, performed: &[Performed], handled: Handled) -> Version {
        let mut versions: Vec<TyId> = handled.version.into_iter().collect();
        let mut is_found = false;
        for performed in performed {
            let effects = self.unifier.effects(performed.row);
            if let Some(error) = effects.error {
                self.error = Some(error);
                return Version::Unknown;
            }
            for effect in effects.known {
                let is_same =
                    |other: &TyId| self.unifier.compare(effect, *other) == Comparison::Equal;
                let is_caught = performed.caught.iter().any(is_same);
                if is_caught || !self.is_version(effect, handled.effect) {
                    continue;
                }
                // Types that can be the same are the same.
                let same = versions
                    .iter()
                    .position(|other| self.unifier.unify(*other, effect).is_ok());
                is_found |= same == Some(0) || versions.is_empty();
                if same.is_none() {
                    versions.push(effect);
                }
            }
        }
        match (&versions[..], handled.version) {
            (&[version, ..], Some(_)) | (&[version], None) if is_found => Version::Found(version),
            (&[one, other, ..], None) => Version::Several(one, other),
            (_, _) => Version::Missing,
        }
    }
}
