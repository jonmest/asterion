//! Finds out how a type implements a trait (TYP-20, TYP-35).

use asterion_resolve::{Generic, ParamId, Signature};
use asterion_span::{ItemId, UnorderedSet};

use crate::checked::Evidence;
use crate::context::{Context, Implemented};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Comparison, Mismatch, Origin, Unifier, VariableKind};
use crate::types::written;
use crate::types::written::{Source, Written};

/// A trait that a type parameter has to implement.
#[derive(Clone, Copy)]
pub(crate) struct Need {
    /// The position of the type parameter.
    pub(crate) parameter: usize,
    /// The trait.
    pub(crate) of: ItemId,
}

/// The traits in the bounds of a declaration, without `NoFail`, which is only for effects.
pub(crate) fn needs(signature: &Signature, context: &Context<'_>) -> Vec<Need> {
    let mut needs = Vec::new();
    for (parameter, generic) in signature.generics.iter().enumerate() {
        let traits = generic.bounds.iter().filter_map(|bound| bound.of.ok());
        let traits = traits.filter(|of| !context.is_no_fail(*of));
        needs.extend(traits.map(|of| Need { parameter, of }));
    }
    needs
}

/// Why a type does not implement a trait.
pub(crate) enum Missing {
    /// This type does not. It can be a part of the type that was asked for.
    Implementation { ty: TyId, of: ItemId },
    /// The answer takes too long to find.
    TooLarge,
}

/// An implementation whose type parameters are variables.
pub(crate) struct Instance {
    pub(crate) arguments: Box<[TyId]>,
    /// The type that it is for.
    pub(crate) target: TyId,
}

impl Instance {
    pub(crate) fn new(of: Implemented<'_>, context: Context<'_>, unifier: &mut Unifier) -> Self {
        let generics = of.signature.generics.iter();
        let arguments = generics.map(|generic| {
            let origin = Origin::Generic {
                name: generic.name,
                of: of.item.name,
            };
            unifier.variable(VariableKind::Any, origin, generic.node)
        });
        let arguments: Box<[_]> = arguments.collect();
        let source = Source::new(&of.signature.types, &arguments);
        let target = Written::silent(context, of.item, &mut unifier.types, |written| {
            written.ty(of.implementation.target, source)
        });
        Self { arguments, target }
    }
}

/// Finds out how types implement traits, as seen from one declaration.
pub(crate) struct Search<'program, 'state> {
    context: Context<'program>,
    /// The type parameters of the declaration. Their bounds say what they implement.
    generics: &'state [Generic],
    unifier: &'state mut Unifier,
    /// What is being looked for, from the outside to the inside.
    open: Vec<(TyId, ItemId)>,
}

impl<'program, 'state> Search<'program, 'state> {
    pub(crate) fn new(
        context: Context<'program>,
        generics: &'state [Generic],
        unifier: &'state mut Unifier,
    ) -> Self {
        Self {
            context,
            generics,
            unifier,
            open: Vec::new(),
        }
    }

    /// Finds out how `ty`, which contains no variables, implements the trait `of`.
    pub(crate) fn find(&mut self, ty: TyId, of: ItemId) -> Result<Evidence, Missing> {
        let ty = self.unifier.resolve(ty);
        let missing = Missing::Implementation { ty, of };
        match *self.unifier.get(ty) {
            Ty::Error(_) => return Ok(Evidence::Error),
            Ty::Param(parameter) => {
                if let Some(path) = self.path(parameter, of) {
                    return Ok(Evidence::Parameter { parameter, path });
                }
            }
            Ty::Primitive(_)
            | Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_) => {}
        }
        // Two implementations for all types can ask for each other without end.
        if self.open.contains(&(ty, of)) {
            return Err(missing);
        }
        self.unifier
            .step(self.open.len())
            .map_err(|_| Missing::TooLarge)?;
        let mut has_broken = false;
        for item in self.context.implementations.of(of) {
            let Some(found) = self.usable(*item) else {
                has_broken = true;
                continue;
            };
            let instance = Instance::new(found, self.context, self.unifier);
            if self.unifier.types.has_error(instance.target) {
                has_broken = true;
                continue;
            }
            match self.unifier.unify(instance.target, ty) {
                Ok(()) => {
                    self.open.push((ty, of));
                    let evidence = self.conditions(found.signature, &instance.arguments);
                    self.open.pop();
                    return Ok(Evidence::Implementation {
                        item: *item,
                        arguments: instance.arguments,
                        evidence: evidence?,
                    });
                }
                Err(Mismatch::TooLarge) => return Err(Missing::TooLarge),
                Err(_) => {}
            }
        }
        // The implementation with the mistake could be the one for this type.
        if has_broken {
            return Ok(Evidence::Error);
        }
        Err(missing)
    }

    /// How types implement everything that a declaration asks for (TYP-35).
    fn conditions(
        &mut self,
        signature: &Signature,
        arguments: &[TyId],
    ) -> Result<Box<[Evidence]>, Missing> {
        let needs = needs(signature, &self.context).into_iter();
        needs
            .filter_map(|need| Some(self.find(*arguments.get(need.parameter)?, need.of)))
            .collect()
    }

    /// Whether a type implements a trait, without looking at what an implementation asks for. The
    /// type can still contain variables.
    pub(crate) fn is_possible(&mut self, ty: TyId, of: ItemId) -> bool {
        if let Ty::Param(parameter) = *self.unifier.get(ty)
            && self.path(parameter, of).is_some()
        {
            return true;
        }
        let mut all = self.context.implementations.of(of).iter();
        all.any(|item| {
            let Some(found) = self.usable(*item) else {
                return false;
            };
            let instance = Instance::new(found, self.context, self.unifier);
            let is_possible = !self.unifier.types.has_error(instance.target)
                && self.unifier.compare(instance.target, ty) != Comparison::Different;
            self.unifier.discard(&instance.arguments);
            is_possible
        })
    }

    /// An implementation, unless it has effects as parameters, which is not supported.
    fn usable(&self, item: ItemId) -> Option<Implemented<'program>> {
        let found = self.context.implementation(item);
        found.filter(|found| !written::has_row_parameters(found.signature))
    }

    /// The traits that lead from a bound of a type parameter to the trait `of` (TYP-36).
    fn path(&self, parameter: ParamId, of: ItemId) -> Option<Box<[ItemId]>> {
        let generic = self.generics.get(parameter.position())?;
        let bounds = generic.bounds.iter().filter_map(|bound| bound.of.ok());
        let mut paths: Vec<Vec<ItemId>> = bounds.map(|bound| vec![bound]).collect();
        let mut seen = UnorderedSet::default();
        // The shortest path comes first.
        while !paths.is_empty() {
            let mut longer = Vec::new();
            for path in paths {
                let Some(last) = path.last().copied() else {
                    continue;
                };
                if last == of {
                    return Some(path.into());
                }
                if !seen.insert(last) {
                    continue;
                }
                let declared = self.context.declared_trait(last);
                let required = declared.iter().flat_map(|declared| &declared.required);
                let required = required.filter_map(|bound| bound.of.ok());
                longer.extend(required.map(|next| {
                    let mut path = path.clone();
                    path.push(next);
                    path
                }));
            }
            paths = longer;
        }
        None
    }
}
