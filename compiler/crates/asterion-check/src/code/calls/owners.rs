//! Which functions of a module can be called with the name of a type before the dot, as in
//! `Duration.seconds(5)` (EXP-40).

use asterion_diag::{ErrorReported, Report};
use asterion_resolve::{CalledOn, Given, OfType, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker::{self, Checker};
use crate::code::methods;
use crate::types::ty::{Ty, TyId};
use crate::types::written;
use crate::types::written::{FunctionTypes, Source, Written};

impl Checker<'_, '_> {
    /// The report for `Duration.parse`, where the function `parse` is about another type.
    pub(crate) fn function_of_other_type(
        &mut self,
        function: ItemId,
        ty: TyId,
        node: NodeId,
    ) -> ErrorReported {
        let owner = self.head(ty);
        let name = self.text(function.name);
        let module = self.module_of(function);
        let result = self
            .types_of(function)
            .and_then(|types| types.last().copied());
        let result = result.filter(|ty| matches!(self.unifier.get(*ty), Ty::Named(..)));
        let result = result.filter(|ty| {
            let found = self.function_of(*ty, function.name, CalledOn::Type);
            matches!(found, OfType::Function(found) if found.id == function)
        });
        let result = result.map(|ty| self.head(ty));
        let what = match &result {
            Some(result) => format!("gives `{result}`"),
            None => format!("neither takes nor gives `{owner}`"),
        };
        let message = format!("there is no `{owner}.{name}`: `{name}` in `{module}` {what}");
        let mut report = Report::new(SpecRule::EXP_40, self.place(node), message);
        if let Some(other) = self.alike_for(function, ty) {
            report = report.note(format!(
                "for `{owner}`, write `{}(...)`",
                self.item_text(other)
            ));
        }
        let modules = self.context.program().modules;
        let is_ours = modules.package_of(function.file) == modules.package_of(self.item.file);
        self.report(match result {
            Some(result) => report.note(format!("for `{result}`, write `{result}.{name}(...)`")),
            // [MOD-40]
            None if !is_ours && modules.index_of(function.file).is_some() => report,
            None => report.note(format!("write `{}(...)`", self.item_text(function))),
        })
    }

    /// A function of the same module about the type `ty` whose name says that it does the same,
    /// as `parse_duration` for `parse`.
    fn alike_for(&self, function: ItemId, ty: TyId) -> Option<ItemId> {
        let owner = self.owner_of_type(ty)?;
        let (program, all) = (self.context.program(), self.context.signatures);
        let place = program.modules.place_of(function);
        let is_alike = |given: &Given<'_>| {
            let other = self.text(given.item.id.name);
            let rest = other.strip_prefix(&self.text(function.name));
            rest.is_some_and(|rest| rest.starts_with('_'))
                && methods::is_function(&given.item.kind)
                && given.is_for(self.item.file, program.modules)
                && all(given.item.id).is_none_or(|signature| signature.takes_or_gives(owner, all))
        };
        let given = program.all_given(place).into_iter();
        given.filter(is_alike).map(|given| given.item.id).next()
    }

    /// The types of the parameters of a function, and of its result, which comes last.
    fn types_of(&mut self, function: ItemId) -> Option<Vec<TyId>> {
        let types = self.declared_types(function)?;
        let parameters = types.parameters.iter().copied();
        Some(parameters.chain([types.result]).collect())
    }

    /// The types of the parameters of a function.
    pub(crate) fn parameters_of(&mut self, function: ItemId) -> Option<Box<[TyId]>> {
        Some(self.declared_types(function)?.parameters)
    }

    /// The types of the parameters of a function, and the one of its result.
    pub(crate) fn declared_types(&mut self, function: ItemId) -> Option<FunctionTypes> {
        let signature = (self.context.signatures)(function)?;
        let SignatureKind::Function(declared) = &signature.kind else {
            return None;
        };
        let types = &mut self.unifier.types;
        let own = checker::own_parameters(function, signature, &self.context, types);
        let source = Source::new(signature, &own);
        Some(Written::silent(self.context, function, types, |written| {
            written::function_types(written, declared, source)
        }))
    }

    /// The name of a type without what is in its brackets.
    pub(crate) fn head(&self, ty: TyId) -> String {
        if let Ty::Named(item, _) = self.unifier.get(ty) {
            return self.text(item.name);
        }
        if let Ty::Array(_) = self.unifier.get(ty) {
            return "Array".to_owned();
        }
        self.writer().text(ty)
    }

    /// The path of the module of a function, such as `std/time`.
    fn module_of(&self, function: ItemId) -> String {
        let path = self.context.program().modules.path_to(function);
        path.unwrap_or_default()
    }
}
