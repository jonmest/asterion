//! Associated types as they are written, as in `I.Item` (TYP-34).

use asterion_diag::Report;
use asterion_resolve::{ParamId, TypeDefinition};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::traits::bounds;
use crate::traits::bounds::{Fixed, Known, WrittenIn};
use crate::types::ty::{Associated, Ty, TyId};
use crate::types::written;
use crate::types::written::{Replaced, Source, Written};

impl Written<'_, '_> {
    /// `Self.Item` in an implementation that gets `Item` from a required trait.
    // [TYP-34]
    pub(super) fn chosen(
        &mut self,
        of: TyId,
        implementation: ItemId,
        name: Symbol,
        node: NodeId,
    ) -> TyId {
        match bounds::required_with(implementation, name, &self.context) {
            Ok(by) => self.add(Ty::Associated(Associated { of, by, name }), node),
            Err(problem) => {
                let message = problem.message(name, &self.context);
                let error = self.error(SpecRule::TYP_34, node, message);
                self.types.error(error)
            }
        }
    }

    // [TYP-34]
    pub(super) fn associated(
        &mut self,
        param: ParamId,
        name: Symbol,
        source: Source<'_>,
        node: NodeId,
    ) -> TyId {
        let position = param.position();
        let found = (
            source.generics.get(position),
            source.arguments.get(position),
        );
        let (Some(generic), Some(of)) = found else {
            return self.broken(node, "a type parameter has no argument");
        };
        let traits = bounds::traits_with(&generic.bounds, name, &self.context);
        let (of_name, text) = (self.context.text(generic.name), self.context.text(name));
        let problem = match traits[..] {
            // In a trait, `Self` has the trait itself and those that it requires.
            [] if of_name == "Self" => format!(
                "does not exist, because the trait has no `type {text}`, and neither have the \
                 traits that it requires"
            ),
            [] => "does not exist, because no trait of this type parameter has it".to_owned(),
            [by] => match bounds::known(&generic.bounds, by, name, &self.context) {
                Known::Open if self.is_in_type_definition() => {
                    let what = "types of type parameters in records and variants are";
                    let place = self.place(self.origin.unwrap_or(node));
                    let report = Report::new(SpecRule::TYP_34, place, written::not_supported(what));
                    let error = self.report(report);
                    return self.types.error(error);
                }
                Known::Open => {
                    let of = *of;
                    return self.add(Ty::Associated(Associated { of, by, name }), node);
                }
                // `I: Iter[Item = I.Item]`
                Known::Fixed(_) if self.fixed.contains(&Replaced { of: *of, name }) => {
                    "stands for itself".to_owned()
                }
                Known::Fixed(fixed) => {
                    self.fixed.push(Replaced { of: *of, name });
                    let ty = self.fixed(fixed, *of, source, node);
                    self.fixed.pop();
                    return ty;
                }
            },
            [first, second, ..] => {
                let names = [first, second].map(|of| self.context.text(of.name));
                let [first, second] = names;
                format!("can be the type of `{first}` or of `{second}`")
            }
        };
        let message = format!("`{of_name}.{text}` {problem}");
        let error = self.error(SpecRule::TYP_34, node, message);
        self.types.error(error)
    }

    /// Whether the declaration is a record, a sum type, or an `opaque` type. Their values would
    /// have to find out what such a type stands for wherever they are taken apart.
    fn is_in_type_definition(&self) -> bool {
        let declared = self.context.declared(self.item);
        declared.is_some_and(|declared| !matches!(declared.definition, TypeDefinition::Alias(_)))
    }

    /// The type that a bound of `of` fixes.
    pub(crate) fn fixed(
        &mut self,
        fixed: Fixed,
        of: TyId,
        source: Source<'_>,
        node: NodeId,
    ) -> TyId {
        let WrittenIn::Trait(item) = fixed.written_in else {
            // The bounds are in the signature, also when the type is written in code.
            return self.ty(fixed.ty, source.of_bounds());
        };
        let Some(signature) = self.context.trait_signature(item) else {
            return self.broken(node, "a trait has no signature");
        };
        if item == self.item {
            return self.ty(fixed.ty, Source::new(signature, &[of]));
        }
        // The trait reports its own problems.
        let before = self.origin;
        self.origin = before.or(Some(node));
        let ty = self.ty(fixed.ty, Source::new(signature, &[of]));
        self.origin = before;
        ty
    }
}
