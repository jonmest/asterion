//! Functions of a type that were probably meant by a name that is nearly right (EXP-64, MOD-32).

use asterion_diag::Report;
use asterion_resolve::{CalledOn, SignatureKind, TypeRef};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use super::related::without_modes;
use crate::checker::Checker;
use crate::traits::search::Search;
use crate::types::ty::TyId;

impl Checker<'_, '_> {
    /// The trait that the type `ty` does not have, if the first parameter of a function is for a value of
    /// any type with it, as that of `http.json` for a `Response`.
    pub(super) fn lacks_a_trait(&mut self, function: ItemId, ty: TyId) -> Option<ItemId> {
        let signature = (self.context.signatures)(function)?;
        let SignatureKind::Function(declared) = &signature.kind else {
            return None;
        };
        let first = declared.parameters.first()?;
        let TypeRef::Param(parameter) = without_modes(signature, first.ty) else {
            return None;
        };
        let generic = signature.generics.get(parameter.position());
        let bounds = generic.map_or(&[][..], |generic| &generic.bounds);
        let mut traits = bounds.iter().filter_map(|bound| bound.of.ok());
        traits.find(|of| {
            let mut search = Search::new(self.context, self.signature, &mut self.unifier);
            matches!(search.is_possible(ty, *of), Ok(false))
        })
    }

    /// The report about `response.text()`, where the type itself has `read_text`: whoever writes this means
    /// that one, and not a function `text` of the same module that is about something else.
    // [EXP-64], [MOD-32]
    pub(super) fn report_own_name(&self, ty: TyId, name: Symbol, node: NodeId) -> Option<Report> {
        let written = self.text(name);
        let names = self.own_names(ty, &written);
        let called = asterion_resolve::called(&written, &names)?;
        let advice = match &names[..] {
            [only] => format!("{called}, as in `{}`", self.example_call(ty, only)),
            _ => called,
        };
        let report = Report::new(
            SpecRule::EXP_39,
            self.place(node),
            self.no_function(ty, name),
        );
        let report = report.note(advice);
        Some(asterion_resolve::with_names(report, &written, &names))
    }

    /// The functions of the type `ty` that people may call `written`: those that are also known as it, or
    /// else those that have it as a word of their names.
    // [MOD-32]
    pub(super) fn own_names(&self, ty: TyId, written: &str) -> Vec<String> {
        let names = self.other_names(ty, written);
        if names.is_empty() {
            self.names_with_word(ty, written)
        } else {
            names
        }
    }

    /// The functions on a value of the type `ty` with `word` as one of the words of their names, as
    /// `read_text` has `text`.
    fn names_with_word(&self, ty: TyId, word: &str) -> Vec<String> {
        let functions = self.functions_of(ty, CalledOn::Value).into_iter();
        let functions = functions.filter(|function| self.is_first(function.id, ty));
        let mut names = Vec::new();
        for function in functions {
            let name = self.text(function.id.name);
            if name.split('_').any(|part| part == word) && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }
}
