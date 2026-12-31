//! Finds out what an associated type such as `I.Item` stands for (TYP-34).

use std::mem;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{ParamId, Primitive, Signature, TypeId};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::context::{Context, Implemented};
use crate::traits::bounds;
use crate::traits::bounds::Known;
use crate::traits::declared;
use crate::traits::search::{Instance, Missing, Search};
use crate::types::parameters;
use crate::types::ty::{Associated, Row, Ty, TyId};
use crate::types::unify::{Mismatch, Origin, VariableKind};
use crate::types::written::{Source, Written};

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
        self.simplify_within(ty, node, waiting, 0)
    }

    /// The same, inside of `depth` other types or answers. An implementation can choose a type
    /// that stands for itself, as in `impl[T: Marked] Source for T { type Item = T.Item }`.
    fn simplify_within(
        &mut self,
        ty: TyId,
        node: NodeId,
        waiting: &mut Vec<Waiting>,
        depth: usize,
    ) -> Result<TyId, Missing> {
        let types = &self.unifier.types;
        let mut parts = types.all_parts(ty).into_iter();
        if !parts.any(|part| matches!(types.get(part), Ty::Associated(_))) {
            return Ok(ty);
        }
        let content = types.get(ty).clone();
        let content =
            content.with_parts(|part| self.simplify_within(part, node, waiting, depth + 1))?;
        let Ty::Associated(wanted) = content else {
            return Ok(self.unifier.types.add(content));
        };
        match self.answer(wanted, depth)? {
            Answer::Is(ty) => self.simplify_within(ty, node, waiting, depth + 1),
            // Types are compared by number, so a variable that is known has to be replaced.
            Answer::Open => {
                let of = self.unifier.resolve(wanted.of);
                let open = Associated { of, ..wanted };
                Ok(self.unifier.types.add(Ty::Associated(open)))
            }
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

    fn answer(&mut self, wanted: Associated, depth: usize) -> Result<Answer, Missing> {
        self.unifier.step(depth).map_err(|_| Missing::TooLarge)?;
        let of = self.unifier.resolve(wanted.of);
        match *self.unifier.get(of) {
            Ty::Error(_) => Ok(Answer::Is(of)),
            Ty::Variable(_) => Ok(Answer::Waits),
            Ty::Param(parameter) if self.has_bound(parameter, wanted.by) => {
                match self.of_parameter(parameter, wanted) {
                    // An implementation for every type can still say it.
                    Answer::Open => self.of_open_type(of, wanted),
                    answer @ (Answer::Is(_) | Answer::Waits) => Ok(answer),
                }
            }
            Ty::Associated(_) => self.of_open_type(of, wanted),
            // For a type parameter without a bound, only an implementation for every type can say
            // it, as in `impl[T] Show for T`.
            Ty::Param(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_) => self.of_type(of, wanted),
        }
    }

    /// The answer for a type that is not known here. Without an implementation that fits, it stays
    /// open.
    fn of_open_type(&mut self, of: TyId, wanted: Associated) -> Result<Answer, Missing> {
        match self.of_type(of, wanted) {
            Err(Missing::Implementation { .. }) => Ok(Answer::Open),
            answer => answer,
        }
    }

    /// Whether a bound of the type parameter says that it implements the trait.
    fn has_bound(&self, parameter: ParamId, of: ItemId) -> bool {
        let generic = self.signature.generics.get(parameter.position());
        let bounds = generic.map_or(&[][..], |generic| &generic.bounds);
        let mut traits = bounds.iter().filter_map(|bound| bound.of.ok());
        traits.any(|bound| declared::with_required(bound, &self.context).contains(&of))
    }

    fn of_parameter(&mut self, parameter: ParamId, wanted: Associated) -> Answer {
        let mut fixed = self.unifier.fixed.iter();
        let in_clause = fixed.find(|fixed| {
            fixed.parameter == parameter && fixed.by == wanted.by && fixed.name == wanted.name
        });
        if let Some(fixed) = in_clause {
            return Answer::Is(fixed.ty);
        }
        let signature = self.signature;
        let generic = signature.generics.get(parameter.position());
        let bounds = generic.map_or(&[][..], |generic| &generic.bounds);
        let Known::Fixed(fixed) = bounds::known(bounds, wanted.by, wanted.name, &self.context)
        else {
            return Answer::Open;
        };
        let parameters = self.own_parameters();
        let types = &mut self.unifier.types;
        let source = Source::new(signature, &parameters);
        let of = types.add(Ty::Param(parameter));
        Answer::Is(Written::silent(self.context, wanted.by, types, |written| {
            written.fixed(fixed, of, source, NodeId::ROOT)
        }))
    }

    /// The type parameters of the declaration, as they are used in it.
    pub(super) fn own_parameters(&mut self) -> Vec<TyId> {
        let signature = self.signature;
        let types = &mut self.unifier.types;
        let positions = (0..signature.generics.len()).map(ParamId::new);
        let parameters = positions.map(|id| {
            let parameter = types.add(Ty::Param(id));
            // A type parameter for effects stands for a row of them.
            if parameters::is_row_in(signature, id, &self.context) {
                types.add(Ty::Row(Row::sorted(vec![parameter])))
            } else {
                parameter
            }
        });
        parameters.collect()
    }

    fn of_type(&mut self, of: TyId, wanted: Associated) -> Result<Answer, Missing> {
        let Associated { by, name, .. } = wanted;
        let mut found = None;
        let implementations = self.context.implementations;
        let known = self.unifier.resolve(of);
        for item in &*implementations.that_can_be_for(by, self.unifier.get(known)) {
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
            .map_err(|mismatch| match mismatch {
                Mismatch::Unclear => Missing::Unclear { of: by },
                Mismatch::Different | Mismatch::Endless | Mismatch::TooLarge => Missing::TooLarge,
            })?;
        Ok(self.chosen(found, &instance, wanted.by, name))
    }

    /// The type that an implementation chooses for `wanted`, with the type arguments of
    /// `instance`.
    pub(super) fn chosen_by(
        &mut self,
        found: Implemented<'_>,
        instance: &Instance,
        wanted: Associated,
    ) -> TyId {
        match self.chosen(found, instance, wanted.by, wanted.name) {
            Answer::Is(ty) => ty,
            Answer::Open | Answer::Waits => self.unifier.types.add(Ty::Associated(wanted)),
        }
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
    pub(super) fn written(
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
        Ok(self.wrong_fixed_types(signature, arguments)?.is_none())
    }

    /// The first type that the bounds of a declaration fix and that is another one for these type
    /// arguments.
    pub(crate) fn wrong_fixed_types(
        &mut self,
        signature: &Signature,
        arguments: &[TyId],
    ) -> Result<Option<Wrong>, Missing> {
        for fixed in fixed_types(signature, arguments, &self.context) {
            let found = self.unifier.types.add(Ty::Associated(fixed.wanted));
            let mut waiting = Vec::new();
            let found = self.simplify(found, NodeId::ROOT, &mut waiting)?;
            let expected = self.written(fixed.wanted.by, fixed.ty, signature, arguments);
            let expected = self.simplify(expected, NodeId::ROOT, &mut waiting)?;
            if self.unifier.unify(found, expected).is_err() {
                return Ok(Some(Wrong {
                    wanted: fixed.wanted,
                    found,
                    expected,
                }));
            }
        }
        Ok(None)
    }

    /// The first type that the trait `of` fixes after its colon and that the implementations for
    /// `target` choose differently (TYP-36).
    pub(crate) fn wrong_fixed(
        &mut self,
        of: ItemId,
        target: TyId,
    ) -> Result<Option<Wrong>, Missing> {
        let found = self
            .context
            .declared_trait(of)
            .zip(self.context.trait_signature(of));
        let Some((declared, signature)) = found else {
            return Ok(None);
        };
        for fixed in bounds::fixed(&declared.required, &self.context) {
            let wanted = Associated {
                of: target,
                by: fixed.by,
                name: fixed.name,
            };
            let mut waiting = Vec::new();
            let found = self.unifier.types.add(Ty::Associated(wanted));
            let found = self.simplify(found, NodeId::ROOT, &mut waiting)?;
            let expected = self.written(of, fixed.ty, signature, &[target]);
            let expected = self.simplify(expected, NodeId::ROOT, &mut waiting)?;
            if self.unifier.unify(found, expected).is_err() {
                return Ok(Some(Wrong {
                    wanted,
                    found,
                    expected,
                }));
            }
        }
        Ok(None)
    }
}

/// An associated type that an implementation chooses differently than a trait needs.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wrong {
    pub(crate) wanted: Associated,
    pub(crate) found: TyId,
    pub(crate) expected: TyId,
}

/// `Item = i32` in a bound, where the type parameters of the declaration are known.
struct Fixed {
    wanted: Associated,
    ty: TypeId,
}

fn fixed_types(signature: &Signature, arguments: &[TyId], context: &Context<'_>) -> Vec<Fixed> {
    let mut all = Vec::new();
    for (generic, of) in signature.generics.iter().zip(arguments) {
        for fixed in bounds::fixed(&generic.bounds, context) {
            let (by, name) = (fixed.by, fixed.name);
            let wanted = Associated { of: *of, by, name };
            all.push(Fixed {
                wanted,
                ty: fixed.ty,
            });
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

    /// Replaces the associated types in the type of a field (TYP-34). That a type argument does
    /// not implement the trait is reported where the type is named, or where the value is
    /// created (TYP-20).
    pub(crate) fn simplify_field(&mut self, ty: TyId, node: NodeId) -> TyId {
        let mut waiting = mem::take(&mut self.waiting);
        let mut search = Search::new(self.context, self.signature, &mut self.unifier);
        let simple = search.simplify(ty, node, &mut waiting);
        self.waiting = waiting;
        match simple {
            Ok(simple) => simple,
            Err(Missing::Implementation { .. }) => {
                let message = "a type argument does not implement a trait that its type requires";
                let report = Report::new(SpecRule::TYP_20, self.place(node), message);
                let error = Diagnostics::default().error(report);
                self.poison(error)
            }
            Err(missing) => self.no_associated_type(&missing, node),
        }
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
        let found = match search.answer(wanted, 0) {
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
        // It would be reported again for other types of the trait, and with the traits of
        // this type.
        if let Missing::Implementation { of, .. } | Missing::Unclear { of } = *missing {
            let known = WithoutTrait { node, of };
            if let Some(error) = self.error
                && self.without_trait.contains(&known)
            {
                return self.poison(error);
            }
            self.without_trait.push(known);
        }
        match *missing {
            Missing::Implementation { ty, of } => {
                let advice = if let Ty::Named(item, _) = *self.unifier.get(ty) {
                    self.instead_of(item, of)
                } else if self.unifier.is(ty, Primitive::String)
                    && self.context.prelude_trait("Iter") == Some(of)
                {
                    let advice = "write `text.chars()` for its characters, or `text.lines()` for \
                                  its lines";
                    Some(advice.to_owned())
                } else if self.is_number(ty) && self.context.prelude_trait("Iter") == Some(of) {
                    Some("to count, write a range, as in `for i in 0..count { ... }`".to_owned())
                } else {
                    None
                };
                let (ty, of) = (self.writer().text(ty), self.text(of.name));
                let message = format!("`{ty}` does not implement `{of}`");
                let mut report = Report::new(SpecRule::TYP_20, self.place(node), message);
                if let Some(advice) = advice {
                    report = report.note(advice);
                }
                let error = self.report(report);
                self.poison(error)
            }
            Missing::TooLarge | Missing::Unclear { .. } => {
                self.fail(missing.rule(), node, missing.message())
            }
        }
    }
}
