//! Finds out how a type implements a trait (TYP-20, TYP-35).

use asterion_resolve::{ParamId, Signature};
use asterion_span::{ItemId, UnorderedSet};
use asterion_spec::SpecRule;

use crate::checked::Evidence;
use crate::context::{Context, Implemented};
use crate::types::parameters;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Mismatch, Origin, Unifier, VariableKind};
use crate::types::written::{Source, Written};

/// A trait that a type parameter has to implement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// The position of the type parameter.
    pub parameter: usize,
    /// The trait.
    pub of: ItemId,
}

/// The traits in the bounds of a declaration, without those of effects: only `NoFail` can be
/// there.
pub(crate) fn needs(signature: &Signature, context: &Context<'_>) -> Vec<Need> {
    let mut needs = Vec::new();
    for (parameter, generic) in signature.generics.iter().enumerate() {
        if parameters::is_row_in(signature, ParamId::new(parameter), context) {
            continue;
        }
        let traits = generic.bounds.iter().filter_map(|bound| bound.of.ok());
        let traits = traits.filter(|of| !context.is_no_fail(*of));
        for of in traits {
            let need = Need { parameter, of };
            // `T: Show + Show` asks for the same twice.
            if !needs.contains(&need) {
                needs.push(need);
            }
        }
    }
    needs
}

/// The message for [`Missing::TooLarge`].
pub(crate) const TOO_LARGE: &str = "finding the implementations for this type takes too long";

/// The message for [`Missing::Unclear`].
const UNCLEAR: &str = "this type has one effect several times, and it is not clear which of them \
                       is which one in the implementation of the trait";

/// Why a type does not implement a trait.
pub(crate) enum Missing {
    /// This type does not. It can be a part of the type that was asked for.
    Implementation { ty: TyId, of: ItemId },
    /// The answer takes too long to find.
    TooLarge,
    /// The type has one effect several times, and there are several ways in which they can be
    /// those of an implementation of this trait (EFF-03).
    Unclear { of: ItemId },
}

impl Missing {
    /// The rule that says so, when it is not an implementation that is missing.
    pub(crate) fn rule(&self) -> SpecRule {
        match self {
            Self::Implementation { .. } | Self::TooLarge => SpecRule::ARC_20,
            Self::Unclear { .. } => SpecRule::EFF_03,
        }
    }

    /// The message, when it is not an implementation that is missing.
    pub(crate) fn message(&self) -> &'static str {
        match self {
            Self::Implementation { .. } | Self::TooLarge => TOO_LARGE,
            Self::Unclear { .. } => UNCLEAR,
        }
    }
}

/// An implementation whose type parameters are variables.
pub(crate) struct Instance {
    pub(crate) arguments: Box<[TyId]>,
    /// The type that it is for.
    pub(crate) target: TyId,
}

impl Instance {
    pub(crate) fn new(of: Implemented<'_>, context: Context<'_>, unifier: &mut Unifier) -> Self {
        let generics = of.signature.generics.iter().enumerate();
        let arguments = generics.map(|(position, generic)| {
            let origin = Origin::Generic {
                name: generic.name,
                of: of.item.name,
            };
            let parameter = ParamId::new(position);
            // [EFF-38]
            let kind = if parameters::is_row_in(of.signature, parameter, &context) {
                VariableKind::Row
            } else {
                VariableKind::Any
            };
            unifier.variable(kind, origin, generic.node)
        });
        let arguments: Box<[_]> = arguments.collect();
        let source = Source::new(of.signature, &arguments);
        let target = Written::silent(context, of.item, &mut unifier.types, |written| {
            written.ty(of.implementation.target, source)
        });
        Self { arguments, target }
    }
}

/// Finds out how types implement traits, as seen from one declaration.
pub(crate) struct Search<'program, 'state> {
    pub(super) context: Context<'program>,
    /// The declaration. The bounds of its type parameters say what they implement.
    pub(super) signature: &'state Signature,
    pub(super) unifier: &'state mut Unifier,
    /// What is being looked for, from the outside to the inside.
    open: Vec<(TyId, ItemId)>,
    /// Whether it finds out what a type stands for that the declaration needs a trait of (TYP-104).
    pub(super) is_in_need: bool,
}

impl<'program, 'state> Search<'program, 'state> {
    pub(crate) fn new(
        context: Context<'program>,
        signature: &'state Signature,
        unifier: &'state mut Unifier,
    ) -> Self {
        Self {
            context,
            signature,
            unifier,
            open: Vec::new(),
            is_in_need: false,
        }
    }

    /// Finds out how `ty`, which contains no variables, implements the trait `of`.
    pub(crate) fn find(&mut self, ty: TyId, of: ItemId) -> Result<Evidence, Missing> {
        let ty = self.unifier.resolve(ty);
        let missing = Missing::Implementation { ty, of };
        match *self.unifier.get(ty) {
            // Only a mistake in an implementation leaves a variable.
            Ty::Error(_) | Ty::Variable(_) => return Ok(Evidence::Error),
            Ty::Param(parameter) => {
                if let Some(path) = self.path(parameter, of) {
                    return Ok(Evidence::Parameter { parameter, path });
                }
            }
            Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Associated(_)
            | Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..) => {}
        }
        if let Some(evidence) = self.need_of_self(ty, of) {
            return Ok(evidence);
        }
        // Two implementations for all types can ask for each other without end.
        if self.open.contains(&(ty, of)) || self.has_no_form(ty, of) {
            return Err(missing);
        }
        self.unifier
            .step(self.open.len())
            .map_err(|_| Missing::TooLarge)?;
        let mut has_broken = false;
        let implementations = self.context.implementations;
        for item in &*implementations.that_can_be_for(of, self.unifier.get(ty)) {
            let Some(found) = self.context.implementation(*item) else {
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
                    let mut arguments = instance.arguments.iter();
                    // Nothing decides this type parameter, which is reported there.
                    if arguments.any(|argument| self.unifier.kind(*argument).is_some()) {
                        return Ok(Evidence::Error);
                    }
                    self.open.push((ty, of));
                    let evidence = self.conditions(found.signature, &instance.arguments, missing);
                    self.open.pop();
                    return Ok(Evidence::Implementation {
                        item: *item,
                        arguments: instance.arguments,
                        evidence: evidence?,
                    });
                }
                Err(Mismatch::TooLarge) => return Err(Missing::TooLarge),
                Err(Mismatch::Unclear) => return Err(Missing::Unclear { of }),
                Err(Mismatch::Different | Mismatch::Endless) => {}
            }
        }
        // The implementation with the mistake could be the one for this type.
        if has_broken {
            return Ok(Evidence::Error);
        }
        Err(missing)
    }

    /// How types implement everything that a declaration asks for (TYP-35). `otherwise`
    /// is the answer if they do, but have chosen other types than it needs (TYP-34).
    fn conditions(
        &mut self,
        signature: &Signature,
        arguments: &[TyId],
        otherwise: Missing,
    ) -> Result<Box<[Evidence]>, Missing> {
        let needs = needs(signature, &self.context).into_iter();
        let evidence =
            needs.filter_map(|need| Some(self.find(*arguments.get(need.parameter)?, need.of)));
        let evidence = evidence.collect::<Result<_, _>>()?;
        if self.has_fixed_types(signature, arguments)? {
            Ok(evidence)
        } else {
            Err(otherwise)
        }
    }

    /// Whether a type implements a trait, or could do so once its variables are known.
    pub(crate) fn is_possible(&mut self, ty: TyId, of: ItemId) -> Result<bool, Missing> {
        let ty = self.unifier.resolve(ty);
        let is_unknown = matches!(self.unifier.get(ty), Ty::Error(_))
            || self.unifier.kind(ty) == Some(VariableKind::Any);
        if is_unknown {
            return Ok(true);
        }
        if let Ty::Param(parameter) = *self.unifier.get(ty)
            && self.path(parameter, of).is_some()
        {
            return Ok(true);
        }
        if self.need_of_self(ty, of).is_some() {
            return Ok(true);
        }
        if self.open.contains(&(ty, of)) || self.has_no_form(ty, of) {
            return Ok(false);
        }
        self.unifier
            .step(self.open.len())
            .map_err(|_| Missing::TooLarge)?;
        self.open.push((ty, of));
        let mut is_possible = Ok(false);
        let implementations = self.context.implementations;
        for item in &*implementations.that_can_be_for(of, self.unifier.get(ty)) {
            is_possible = self.could_be(*item, ty);
            if !matches!(is_possible, Ok(false)) {
                break;
            }
        }
        self.open.pop();
        is_possible
    }

    /// Whether an implementation could be the one for a type. Changes nothing.
    pub(super) fn could_be(&mut self, item: ItemId, ty: TyId) -> Result<bool, Missing> {
        let Some(found) = self.context.implementation(item) else {
            return Ok(false);
        };
        let instance = Instance::new(found, self.context, self.unifier);
        let before = self.unifier.changes();
        let fits = self.fits(found, &instance, ty);
        self.unifier.undo(before);
        self.unifier.discard(&instance.arguments);
        fits
    }

    fn fits(
        &mut self,
        found: Implemented<'_>,
        instance: &Instance,
        ty: TyId,
    ) -> Result<bool, Missing> {
        if self.unifier.types.has_error(instance.target) {
            return Ok(false);
        }
        match self.unifier.attempt(instance.target, ty) {
            Ok(()) => {}
            Err(Mismatch::TooLarge) => return Err(Missing::TooLarge),
            // It is one of them, and which one is asked when it is used.
            Err(Mismatch::Unclear) => return Ok(true),
            Err(Mismatch::Different | Mismatch::Endless) => return Ok(false),
        }
        for need in needs(found.signature, &self.context) {
            if let Some(argument) = instance.arguments.get(need.parameter)
                && !self.is_possible(*argument, need.of)?
            {
                return Ok(false);
            }
        }
        // `impl[C: Container[Item = i32]]` is not for a container of text.
        match self.has_fixed_types(found.signature, &instance.arguments) {
            Err(Missing::Implementation { .. }) => Ok(false),
            fits => fits,
        }
    }

    /// The traits that lead from a bound of a type parameter to the trait `of` (TYP-36).
    pub(super) fn path(&self, parameter: ParamId, of: ItemId) -> Option<Box<[ItemId]>> {
        let generic = self.signature.generics.get(parameter.position())?;
        let bounds = generic.bounds.iter().filter_map(|bound| bound.of.ok());
        path(bounds.collect(), of, &self.context)
    }
}

/// Whether the bounds of the type parameter at a position say that it implements a trait.
pub(crate) fn implements(
    signature: &Signature,
    position: usize,
    of: ItemId,
    context: &Context<'_>,
) -> bool {
    let Some(generic) = signature.generics.get(position) else {
        return false;
    };
    let bounds = generic.bounds.iter().filter_map(|bound| bound.of.ok());
    path(bounds.collect(), of, context).is_some()
}

/// The traits that lead from one of `starts` to the trait `of`, because each of them requires the
/// next. Both ends are included.
#[must_use]
pub fn path(starts: Vec<ItemId>, of: ItemId, context: &Context<'_>) -> Option<Box<[ItemId]>> {
    let mut paths: Vec<Vec<ItemId>> = starts.into_iter().map(|start| vec![start]).collect();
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
            let declared = context.declared_trait(last);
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
