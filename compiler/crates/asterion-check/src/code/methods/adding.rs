//! What to write if a type does not have a function, and nothing is there that could have been meant.

use asterion_diag::Report;
use asterion_span::{ItemId, Symbol};

use super::MethodCall;
use crate::checker::Checker;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// Adds how a program gets the function `name` for the type `ty`: in the file of the type, if it is of
    /// this package, and else as a function that is called by its own name. `call` is that of
    /// `value.name()`, and `None` for `Type.name()`.
    // [EXP-39]
    pub(super) fn with_how_to_add(
        &self,
        report: Report,
        ty: TyId,
        name: Symbol,
        call: Option<MethodCall<'_>>,
    ) -> Report {
        let text = self.text(name);
        let declared = match *self.unifier.get(ty) {
            // Nothing is known of a type that the compiler still has to find.
            Ty::Variable(_) | Ty::Error(_) | Ty::Row(_) | Ty::Effect(..) | Ty::Shared(_) => {
                return report;
            }
            Ty::Param(_) | Ty::Associated(_) => {
                return report.note(self.how_to_add_to_any(ty, &text));
            }
            Ty::Named(..) | Ty::Primitive(_) | Ty::Array(_) => self.declaration_of_type(ty),
            Ty::Tuple(_) | Ty::Function(_) => None,
        };
        let value = call.map(|call| self.receiver_text(call.receiver));
        let more = call.is_some_and(|call| !call.arguments.is_empty());
        let Some(item) = declared.filter(|item| self.is_of_this_package(*item)) else {
            let given = match (value, more) {
                (Some(value), false) => value,
                (Some(value), true) => format!("{value}, ..."),
                (None, _) => "...".to_owned(),
            };
            let whose = declared.and_then(|item| self.whose(ty, item));
            let own = format!("write a function of your own and call it `{text}({given})`");
            return report
                .note(whose.map_or_else(|| own.clone(), |whose| format!("{whose}: {own}")));
        };
        let written = self.writer().text(ty);
        let function = match value {
            Some(value) if more => format!("fn {text}({value}: {written}, ...)"),
            Some(value) => format!("fn {text}({value}: {written})"),
            None => format!("fn {text}(...) -> {written}"),
        };
        if item.file == self.item.file {
            return report.note(format!("to add it, write `{function}` in this file"));
        }
        let of = self.name_of_type(ty);
        let note = format!("to add it, write `pub {function}` in the file of `{of}`");
        let label = format!("`{of}` is declared in this file");
        report.note(note).label(self.context.name_of(item), label)
    }

    /// Says that a type is of the standard library or of another package, where nobody can add to it.
    fn whose(&self, ty: TyId, item: ItemId) -> Option<String> {
        let modules = self.context.program().modules;
        let of = if modules.is_in_library(item.file) {
            "the standard library".to_owned()
        } else {
            let path = modules.path_of(item.file)?;
            format!("the package `{}`", path.split('/').next()?)
        };
        Some(format!("`{}` is a type of {of}", self.name_of_type(ty)))
    }

    /// How a type parameter, `Self` in a trait, or a type such as `I.Item` gets a function.
    fn how_to_add_to_any(&self, ty: TyId, text: &str) -> String {
        let around = self.signature.enclosing.map(|enclosing| enclosing.item);
        let around = around.filter(|item| self.context.declared_trait(*item).is_some());
        // The first type parameter in a trait is `Self` (TYP-36).
        if let Some(of) = around
            && matches!(*self.unifier.get(ty), Ty::Param(parameter) if parameter.position() == 0)
        {
            let of = self.text(of.name);
            return format!("to add it, write `fn {text}(self)` in the trait `{of}`");
        }
        let name = self.writer().text(ty);
        // A bound for `I.Item` stands at another type parameter.
        let place = if matches!(self.unifier.get(ty), Ty::Param(_)) {
            format!(" where `{name}` is declared")
        } else {
            String::new()
        };
        format!(
            "`{name}` can be any type, so only the functions of its traits can be called: write a \
             trait with `{text}`, and add it as in `{name}: Trait`{place}"
        )
    }

    /// The implementation to write so that the type `ty` has the functions of the trait `of`. `None` if
    /// this package cannot write one, or if there is one that asks for more than `ty` has.
    // [TYP-21]
    pub(crate) fn implementation_to_write(&self, ty: TyId, of: ItemId) -> Option<String> {
        let declared = self.declaration_of_type(ty);
        let is_own = |item: ItemId| self.is_of_this_package(item);
        if !is_own(of) && !declared.is_some_and(is_own) {
            return None;
        }
        let all = &self.context.implementations;
        let is_there = all.of(of).iter().any(|own| self.is_for(*own, ty));
        let (of, ty) = (self.text(of.name), self.writer().text(ty));
        (!is_there).then(|| format!("`impl {of} for {ty}`"))
    }
}
