//! Operations such as `Store.load`, and which version of an effect is meant.

use asterion_resolve::{ExprId, FunctionSignature};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::Callable;
use crate::code::effects::generics;
use crate::code::effects::scopes::{Performed, Scope};
use crate::found::OperationUse;
use crate::types::parameters;
use crate::types::rows::Effects;
use crate::types::ty::{Row, Ty, TyId};
use crate::types::unify::Comparison;
use crate::types::written;
use crate::types::written::{FunctionTypes, Written};

/// An effect that code around a call handles.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Handled {
    pub(crate) effect: ItemId,
    /// The effect with its type arguments, if they are known.
    pub(crate) version: Option<TyId>,
}

/// Which version of an effect some code has, such as `State[i32]`.
pub(crate) enum Version {
    Found(TyId),
    /// It does not have the effect.
    Missing,
    /// It has at least these two.
    Several(TyId, TyId),
    /// Some effects are not known because of an error.
    Unknown(TyId),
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
            let message = written::not_supported(written::EFFECT_PARAMETERS);
            return Err(self.fail(SpecRule::EFF_38, node, message));
        }
        let arguments = match self.only_version(effect) {
            Some(arguments) => arguments,
            None => self.fresh(declared.signature, effect.name, node),
        };
        let mut operations = declared.operations.iter();
        let Some(operation) = operations.find(|operation| operation.name == name) else {
            let error = self.broken(node, "an operation has no declaration");
            return Err(self.poison(error));
        };
        let all = self.operation_arguments(effect, operation, &arguments);
        let types = self.operation_types(effect, &operation.function, &all);
        if !operation.generics.is_empty() {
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
            result: types.result,
            row: self.unifier.types.add(Ty::Row(Row::sorted(effects))),
        })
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

    /// The type arguments of an effect, if the code here can only have one version of it.
    fn only_version(&mut self, effect: ItemId) -> Option<Box<[TyId]>> {
        let mut versions = Vec::new();
        for scope in self.scopes.iter().rev() {
            match scope {
                Scope::Handler { handled, .. } => {
                    let handled = handled.iter().filter(|handled| handled.effect == effect);
                    for handled in handled {
                        versions.push(handled.version?);
                    }
                }
                Scope::Function { row, .. } => {
                    let effects = self.unifier.effects(*row);
                    if effects.rest.is_some() || effects.error.is_some() {
                        return None;
                    }
                    let is_version = |ty: &TyId| self.is_version(*ty, effect);
                    versions.extend(effects.known.into_iter().filter(is_version));
                    break;
                }
            }
        }
        let first = versions.first().copied()?;
        let is_same = |other: TyId| self.unifier.compare(first, other) == Comparison::Equal;
        if !versions.into_iter().all(is_same) {
            return None;
        }
        if let Ty::Effect(_, arguments) = self.unifier.get(first) {
            return Some(arguments.clone());
        }
        None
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
                return Version::Unknown(self.poison(error));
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
