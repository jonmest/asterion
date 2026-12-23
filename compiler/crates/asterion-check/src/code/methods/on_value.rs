//! Which functions of a module can be called on a value: those whose first parameter takes its type
//! (EXP-64).

use asterion_diag::Report;
use asterion_resolve::SignatureKind;
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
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
