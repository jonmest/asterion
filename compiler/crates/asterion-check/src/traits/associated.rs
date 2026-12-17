//! Finds out what an associated type such as `I.Item` stands for (TYP-34).

use std::mem;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Bound, ParamId, Signature, TypeId};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::context::{Context, Implemented};
use crate::traits::declared;
use crate::traits::search;
use crate::traits::search::{Instance, Missing, Search};
use crate::types::ty::{Associated, Ty, TyId};
use crate::types::unify::{Origin, VariableKind};
use crate::types::written::{Source, Written};

/// What the bounds of a type parameter say about an associated type.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Known {
    /// `I: Iter[Item = i32]` fixes it.
    Fixed(TypeId),
    /// This trait has it.
    Open(ItemId),
}

/// Looks for an associated type in the bounds of a type parameter.
pub(crate) fn in_bounds(bounds: &[Bound], name: Symbol, context: &Context<'_>) -> Option<Known> {
    let mut bindings = bounds.iter().flat_map(|bound| &bound.bindings);
    if let Some(binding) = bindings.find(|binding| binding.name == name) {
        return Some(Known::Fixed(binding.ty));
    }
    let traits = bounds.iter().filter_map(|bound| bound.of.ok());
    let mut traits = traits.flat_map(|of| declared::with_required(of, context));
    traits.find(|of| has(*of, name, context)).map(Known::Open)
}

/// Whether a trait has an associated type, not counting the traits that it requires.
pub(crate) fn has(of: ItemId, name: Symbol, context: &Context<'_>) -> bool {
    let declared = context.declared_trait(of);
    declared.is_some_and(|declared| declared.types.iter().any(|ty| ty.name == name))
}

/// What an associated type stands for.
enum Answer {
    Is(TyId),
    /// Nobody can know it here, because it belongs to a type parameter.
    Open,
    /// It depends on a type that is still to be found out.
    Waits,
}

/// An associated type that depends on a type that is still to be found out.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Waiting {
    wanted: Associated,
    /// What it has to be equal to.
    ty: TyId,
    node: NodeId,
}

/// A place where it was already reported that a type does not implement a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WithoutTrait {
    pub(crate) node: NodeId,
    pub(crate) of: ItemId,
}

impl Search<'_, '_> {
    /// Replaces associated types inside of `ty` by what they stand for. Those that have to wait
    /// become variables, and are added to `waiting`.
    pub(crate) fn simplify(
        &mut self,
        ty: TyId,
        node: NodeId,
        waiting: &mut Vec<Waiting>,
    ) -> Result<TyId, Missing> {
        let types = &self.unifier.types;
        let mut parts = types.all_parts(ty).into_iter();
        if !parts.any(|part| matches!(types.get(part), Ty::Associated(_))) {
            return Ok(ty);
        }
        let content = types.get(ty).clone();
        let content = content.with_parts(|part| self.simplify(part, node, waiting))?;
        let Ty::Associated(wanted) = content else {
            return Ok(self.unifier.types.add(content));
        };
        match self.answer(wanted)? {
            Answer::Is(ty) => self.simplify(ty, node, waiting),
            Answer::Open => Ok(self.unifier.types.add(content)),
            Answer::Waits => {
                let origin = Origin::Generic {
                    name: wanted.name,
                    of: wanted.by.name,
                };
                let ty = self.unifier.variable(VariableKind::Any, origin, node);
                waiting.push(Waiting { wanted, ty, node });
                Ok(ty)
            }
        }
    }

    fn answer(&mut self, wanted: Associated) -> Result<Answer, Missing> {
        self.unifier.step(0).map_err(|_| Missing::TooLarge)?;
        let of = self.unifier.resolve(wanted.of);
        match *self.unifier.get(of) {
            Ty::Error(_) => Ok(Answer::Is(of)),
            Ty::Variable(_) => Ok(Answer::Waits),
            Ty::Param(parameter) => Ok(self.of_parameter(parameter, wanted)),
            Ty::Associated(_) => Ok(Answer::Open),
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..) => self.of_type(of, wanted),
        }
    }

    fn of_parameter(&mut self, parameter: ParamId, wanted: Associated) -> Answer {
        let signature = self.signature;
        let generic = signature.generics.get(parameter.position());
        let known =
            generic.and_then(|generic| in_bounds(&generic.bounds, wanted.name, &self.context));
        let Some(Known::Fixed(ty)) = known else {
            return Answer::Open;
        };
        let positions = (0..signature.generics.len()).map(ParamId::new);
        let types = &mut self.unifier.types;
        let parameters: Vec<_> = positions.map(|id| types.add(Ty::Param(id))).collect();
        Answer::Is(self.written(wanted.by, ty, signature, &parameters))
    }

    fn of_type(&mut self, of: TyId, wanted: Associated) -> Result<Answer, Missing> {
        let Associated { by, name, .. } = wanted;
        let mut found = None;
        for item in self.context.implementations.of(by) {
            if !self.could_be(*item, of)? {
                continue;
            }
            // More has to be known about the type to decide which one it is.
            if found.is_some() {
                return Ok(Answer::Waits);
            }
            found = self.context.implementation(*item);
        }
        let Some(found) = found else {
            return Err(Missing::Implementation { ty: of, of: by });
        };
        let instance = Instance::new(found, self.context, self.unifier);
        self.unifier
            .unify(instance.target, of)
            .map_err(|_| Missing::TooLarge)?;
        Ok(self.chosen(found, &instance, wanted.by, name))
    }

    fn chosen(
        &mut self,
        found: Implemented<'_>,
        instance: &Instance,
        by: ItemId,
        name: Symbol,
    ) -> Answer {
        let Implemented {
            item,
            signature,
            implementation,
        } = found;
        // An opaque type passes on what the type inside has chosen (MOD-17).
        if let Some(inside) = implementation.inside {
            let of = self.written(item, inside, signature, &instance.arguments);
            let ty = Ty::Associated(Associated { of, by, name });
            return Answer::Is(self.unifier.types.add(ty));
        }
        let mut types = implementation.types.iter();
        if let Some(chosen) = types.find(|chosen| chosen.name == name) {
            return Answer::Is(self.written(item, chosen.ty, signature, &instance.arguments));
        }
        // The implementation reports this.
        let place = Location::node(item, implementation.node);
        let report = Report::new(SpecRule::TYP_34, place, "a type is missing");
        let error = Diagnostics::default().error(report);
        Answer::Is(self.unifier.types.error(error))
    }

    /// A type that is written in a signature. Its mistakes are reported there.
    fn written(
        &mut self,
        of: ItemId,
        ty: TypeId,
        signature: &Signature,
        arguments: &[TyId],
    ) -> TyId {
        let source = Source::new(signature, arguments);
        Written::silent(self.context, of, &mut self.unifier.types, |written| {
            written.ty(ty, source)
        })
    }

    /// Whether types are what the bounds of a declaration fix, as in `Iter[Item = i32]`.
    pub(crate) fn has_fixed_types(
        &mut self,
        signature: &Signature,
        arguments: &[TyId],
    ) -> Result<bool, Missing> {
        for fixed in fixed_types(signature, arguments, &self.context) {
            let found = self.unifier.types.add(Ty::Associated(fixed.wanted));
            let mut waiting = Vec::new();
            let found = self.simplify(found, NodeId::ROOT, &mut waiting)?;
            let wanted = self.written(fixed.wanted.by, fixed.ty, signature, arguments);
            let wanted = self.simplify(wanted, NodeId::ROOT, &mut waiting)?;
            if self.unifier.unify(found, wanted).is_err() {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// `Item = i32` in a bound, where the type parameters of the declaration are known.
struct Fixed {
    wanted: Associated,
    ty: TypeId,
}

fn fixed_types(signature: &Signature, arguments: &[TyId], context: &Context<'_>) -> Vec<Fixed> {
    let mut all = Vec::new();
    for (generic, of) in signature.generics.iter().zip(arguments) {
        for bound in &generic.bounds {
            let Ok(of_bound) = bound.of else { continue };
            for binding in &bound.bindings {
                let mut traits = declared::with_required(of_bound, context).into_iter();
                let by = traits.find(|by| has(*by, binding.name, context));
                // A trait without this type is reported at the bound.
                let Some(by) = by else { continue };
                all.push(Fixed {
                    wanted: Associated {
                        of: *of,
                        by,
                        name: binding.name,
                    },
                    ty: binding.ty,
                });
            }
        }
    }
    all
}

impl Checker<'_, '_> {
    /// Replaces the associated types in a type that comes from the signature of `item`.
    pub(crate) fn simplify(&mut self, ty: TyId, node: NodeId) -> TyId {
        let mut waiting = mem::take(&mut self.waiting);
        let mut search = Search::new(self.context, self.signature, &mut self.unifier);
        let simple = search.simplify(ty, node, &mut waiting);
        self.waiting = waiting;
        simple.unwrap_or_else(|missing| self.no_associated_type(&missing, node))
    }

    /// Remembers that the type arguments have to fit bounds such as `Iter[Item = i32]`.
    pub(crate) fn fix_types(&mut self, signature: &Signature, arguments: &[TyId], node: NodeId) {
        for Fixed { wanted, ty } in fixed_types(signature, arguments, &self.context) {
            let source = Source::new(signature, arguments);
            let types = &mut self.unifier.types;
            let ty = Written::silent(self.context, self.item, types, |written| {
                written.ty(ty, source)
            });
            let ty = self.simplify(ty, node);
            self.waiting.push(Waiting { wanted, ty, node });
        }
    }

    /// Finds out what the associated types are that had to wait. One can decide another, so this
    /// goes on until nothing changes.
    pub(crate) fn settle_associated_types(&mut self) {
        loop {
            let all = mem::take(&mut self.waiting);
            let count = all.len();
            for waiting in all {
                self.settle(waiting);
            }
            if self.waiting.len() >= count {
                return;
            }
        }
    }

    fn settle(&mut self, waiting: Waiting) {
        let Waiting { wanted, ty, node } = waiting;
        let mut search = Search::new(self.context, self.signature, &mut self.unifier);
        let found = match search.answer(wanted) {
            Ok(Answer::Waits) => {
                self.waiting.push(waiting);
                return;
            }
            Ok(Answer::Is(found)) => self.simplify(found, node),
            Ok(Answer::Open) => self.unifier.types.add(Ty::Associated(Associated {
                of: self.unifier.resolve(wanted.of),
                ..wanted
            })),
            Err(missing) => self.no_associated_type(&missing, node),
        };
        if self.unifier.unify(ty, found).is_err() {
            let writer = self.writer();
            let (found, wanted_type) = writer.both(found, ty);
            let (name, of) = (self.text(wanted.name), writer.text(wanted.of));
            let message = format!("`{name}` of `{of}` should be `{wanted_type}`, but is `{found}`");
            self.fail(SpecRule::TYP_34, node, message);
        }
    }

    fn no_associated_type(&mut self, missing: &Missing, node: NodeId) -> TyId {
        match *missing {
            Missing::Implementation { ty, of } => {
                // It would be reported again for other types of the trait, and with the traits of
                // this type.
                let known = WithoutTrait { node, of };
                if let Some(error) = self.error
                    && self.without_trait.contains(&known)
                {
                    return self.poison(error);
                }
                self.without_trait.push(known);
                let (ty, of) = (self.writer().text(ty), self.text(of.name));
                let message = format!("`{ty}` does not implement `{of}`");
                self.fail(SpecRule::TYP_20, node, message)
            }
            Missing::TooLarge => self.fail(SpecRule::ARC_20, node, search::TOO_LARGE),
        }
    }
}

/// What is wrong with the types that a bound fixes.
pub(crate) fn problem_of_bound(
    bound: &Bound,
    context: &Context<'_>,
) -> Option<(NodeId, SpecRule, String)> {
    let of = bound.of.ok()?;
    let traits = declared::with_required(of, context);
    let is_unknown = |name| !traits.iter().any(|of| has(*of, name, context));
    let mut bindings = bound.bindings.iter();
    let binding = bindings.find(|binding| is_unknown(binding.name))?;
    let (of, name) = (context.text(of.name), context.text(binding.name));
    let message = format!("the trait `{of}` has no type called `{name}`");
    Some((binding.node, SpecRule::TYP_34, message))
}
