//! Functions beside a trait, which every type with the trait has: `items.sum()` calls
//! `fn sum[I: Iter[Item = T], T: Zero](items: I) -> T` of the module of `Iter` (TYP-83).

use asterion_diag::Report;
use asterion_resolve::{ParamId, SignatureKind, TypeRef};
use asterion_span::{ItemId, NodeId, Symbol};

use crate::checker::Checker;
use crate::traits::calls::Form;
use crate::traits::search::Search;
use crate::types::ty::TyId;

/// A function beside a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Beside {
    pub(crate) function: ItemId,
    /// The type parameter that stands for the type with the trait.
    pub(crate) parameter: ParamId,
}

impl Checker<'_, '_> {
    /// The function `name` for a type, if it is beside a trait that the type implements and that code
    /// in this file can name. `None` if there is none.
    // [TYP-83]
    pub(crate) fn beside_trait(
        &mut self,
        ty: TyId,
        name: Symbol,
        form: Form,
        node: NodeId,
    ) -> Option<Result<Beside, TyId>> {
        let mut found: Vec<Beside> = Vec::new();
        for of in self.traits_beside(name) {
            let Some(beside) = self.beside(of, name, form) else {
                continue;
            };
            let mut search = Search::new(self.context, self.signature, &mut self.unifier);
            if matches!(search.is_possible(ty, of), Ok(true)) && !found.contains(&beside) {
                found.push(beside);
            }
        }
        let first = *found.first()?;
        if found.len() == 1 {
            return Some(Ok(first));
        }
        if let Some(error) = self.unifier.error_in(ty) {
            return Some(Err(self.poison(error)));
        }
        let called: Vec<_> = found
            .iter()
            .map(|beside| format!("`{}`", self.item_text(beside.function)))
            .collect();
        let message = format!(
            "several functions `{}` are for this type: {}",
            self.text(name),
            called.join(", ")
        );
        let report = Report::new(form.rule(), self.place(node), message);
        let advice = "import the one that is meant, and call it without a dot";
        let error = self.report(report.note(advice.to_owned()));
        Some(Err(self.poison(error)))
    }

    /// The functions beside a trait that can be called on a value.
    pub(crate) fn all_beside(&self, of: ItemId) -> Vec<ItemId> {
        let functions = self.functions_of_module(of.file).into_iter();
        let functions =
            functions.filter(|function| self.parameter_with(*function, of, Form::Value).is_some());
        functions.collect()
    }

    /// The trait that a function is beside.
    pub(super) fn trait_of(&self, function: ItemId) -> Option<ItemId> {
        let mut traits = self.context.implementations.traits();
        traits.find(|of| {
            of.file == function.file && self.parameter_with(function, *of, Form::Value).is_some()
        })
    }

    /// The traits that code in this file can name and whose module has a function with this name.
    fn traits_beside(&self, name: Symbol) -> Vec<ItemId> {
        let traits = self.context.implementations.traits();
        let traits = traits.filter(|of| {
            self.usable_function(of.file, name).is_some()
                && self.context.names.can_name_trait(*of, self.item.file)
        });
        traits.collect()
    }

    fn beside(&self, of: ItemId, name: Symbol, form: Form) -> Option<Beside> {
        let function = self.usable_function(of.file, name)?;
        let parameter = self.parameter_with(function, of, form)?;
        Some(Beside {
            function,
            parameter,
        })
    }

    /// The type parameter with the trait as a bound that is the type of the first parameter of a
    /// function, or for a call on a type, also of its result.
    fn parameter_with(&self, function: ItemId, of: ItemId, form: Form) -> Option<ParamId> {
        let signature = (self.context.signatures)(function)?;
        let SignatureKind::Function(declared) = &signature.kind else {
            return None;
        };
        let first = declared.parameters.first().map(|parameter| parameter.ty);
        let result = Some(declared.result).filter(|_| form == Form::Type);
        let mut types = first.into_iter().chain(result);
        types.find_map(|mut ty| {
            // `local I`
            while let TypeRef::WithModes(_, inside) = signature.types[ty].content {
                ty = inside;
            }
            let TypeRef::Param(parameter) = signature.types[ty].content else {
                return None;
            };
            let generic = signature.generics.get(parameter.position())?;
            let mut bounds = generic.bounds.iter();
            let is_it = bounds.any(|bound| bound.of.ok() == Some(of));
            is_it.then_some(parameter)
        })
    }

    /// Says what the type parameter of a function beside a trait is that was called on a type.
    pub(crate) fn stands_for(&mut self, beside: Beside, ty: TyId) {
        if let Some(last) = self.found.functions.last()
            && let Some(own) = last.used.arguments.get(beside.parameter.position())
        {
            let _is_new = self.unifier.unify(*own, ty);
            self.settle_associated_types();
        }
    }
}
