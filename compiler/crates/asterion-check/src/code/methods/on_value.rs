//! Which functions of a module can be called on a value: those whose first parameter takes its type
//! (EXP-64).

use asterion_diag::Report;
use asterion_resolve::{SignatureKind, TypeRef};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use super::related::without_modes;
use crate::checker::Checker;
use crate::traits::search::Search;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// The function `name` for a value of the type `ty`: from the module that declares the type, or
    /// from an index that passes it on. One that takes something else first is passed over.
    // [EXP-64]
    pub(crate) fn function_on_value(&mut self, ty: TyId, name: Symbol) -> Option<ItemId> {
        let found = self.module_functions(ty, name).into_iter();
        let mut found = found.filter(|function| self.takes_as_first(*function, ty));
        found.next()
    }

    /// Whether the first parameter of a function takes a value of the type `ty`, without a look at
    /// what is in its brackets: that is reported at the value.
    fn takes_as_first(&mut self, function: ItemId, ty: TyId) -> bool {
        // What is wrong with the function is reported where it is declared.
        let Some(parameters) = self.parameters_of(function) else {
            return true;
        };
        let Some(first) = parameters.first() else {
            return false;
        };
        let is_open = matches!(
            self.unifier.get(*first),
            Ty::Param(_) | Ty::Associated(_) | Ty::Variable(_) | Ty::Error(_)
        );
        is_open || self.is_same_type(*first, ty)
    }

    /// Whether the first parameter of a function is for a value of any type with a trait that the type `ty`
    /// does not have, as that of `http.json` for a `Response`.
    pub(super) fn lacks_a_trait(&mut self, function: ItemId, ty: TyId) -> bool {
        let Some(signature) = (self.context.signatures)(function) else {
            return false;
        };
        let SignatureKind::Function(declared) = &signature.kind else {
            return false;
        };
        let Some(first) = declared.parameters.first() else {
            return false;
        };
        let TypeRef::Param(parameter) = without_modes(signature, first.ty) else {
            return false;
        };
        let generic = signature.generics.get(parameter.position());
        let bounds = generic.map_or(&[][..], |generic| &generic.bounds);
        bounds.iter().filter_map(|bound| bound.of.ok()).any(|of| {
            let mut search = Search::new(self.context, self.signature, &mut self.unifier);
            matches!(search.is_possible(ty, of), Ok(false))
        })
    }

    /// The report about `response.text()`, where `text` in the module of the type takes something
    /// else first. `None` if the module has no such function.
    // [EXP-64]
    pub(super) fn report_other_first(
        &mut self,
        ty: TyId,
        name: Symbol,
        node: NodeId,
    ) -> Option<Report> {
        let function = self.module_functions(ty, name).first().copied()?;
        let first = self.parameters_of(function)?.first().copied();
        let called = self.item_text(function);
        let owner = self.name_of_type(ty);
        let takes = match first {
            Some(first) => format!("takes a value of `{}` first", self.writer().text(first)),
            None => "takes no arguments".to_owned(),
        };
        let message = format!("`{called}` {takes}, so it cannot be called on this `{owner}`");
        let needed = self.needed_names(function).join(", ");
        let report = Report::new(SpecRule::EXP_64, self.place(node), message);
        Some(report.note(format!("this function is called as `{called}({needed})`")))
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
        let functions = self.modules_of(ty);
        let functions = functions.flat_map(|module| self.functions_of_module(module));
        let is_on_value = |function: &ItemId| {
            let first = self.first_type(*function);
            first.is_some_and(|first| self.is_head(first, ty))
        };
        let mut names = Vec::new();
        for function in functions.filter(is_on_value) {
            let name = self.text(function.name);
            if name.split('_').any(|part| part == word) && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// The names of the parameters that every call of a function has to give.
    fn needed_names(&self, function: ItemId) -> Vec<String> {
        let signature = (self.context.signatures)(function);
        let Some(SignatureKind::Function(declared)) = signature.map(|found| &found.kind) else {
            return Vec::new();
        };
        let needed = declared.parameters.iter();
        let needed = needed.filter(|parameter| parameter.default.is_none());
        needed.map(|parameter| self.text(parameter.name)).collect()
    }
}
