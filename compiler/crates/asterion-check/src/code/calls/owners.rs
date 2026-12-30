//! Which functions of a module can be called with the name of a type or an effect before the dot,
//! as in `Duration.seconds(5)` and `Files.read_text(path)` (EXP-40).

use asterion_diag::{ErrorReported, Report};
use asterion_resolve::{CalledOn, ExprId, FunctionSignature, Given, OfType, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker::{self, Checker};
use crate::code::calls::Callable;
use crate::code::methods;
use crate::types::headline;
use crate::types::ty::{Ty, TyId};
use crate::types::written;
use crate::types::written::{FunctionTypes, Source, Written};

/// The most operations of an effect that a message lists.
const LISTED: usize = 6;

impl Checker<'_, '_> {
    /// `Files.read_text`, where the module of `effect` has `function`, which is no operation of it: one
    /// function with this name there has to use the effect.
    // [EXP-40], [EXP-62]
    pub(crate) fn function_of_effect(
        &mut self,
        id: ExprId,
        effect: ItemId,
        function: ItemId,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        let all = self.context.signatures;
        let program = self.context.program();
        let found = program.functions_named(effect, function.name, self.item.file);
        let mut found = found.into_iter().filter(|function| {
            all(function.id).is_none_or(|signature| signature.has_effect(effect, all))
        });
        if let Some(function) = found.next() {
            return self.function(id, function.id, node);
        }
        let (owner, name) = (self.text(effect.name), self.text(function.name));
        let message = format!(
            "`{owner}` has no operation `{name}`, and `{name}` in `{}` does not use `{owner}`",
            self.module_of(function)
        );
        let mut report = Report::new(SpecRule::EXP_40, self.place(node), message);
        let used = self.signature_of(function).into_iter();
        let used = used.flat_map(|function| &function.effects.effects);
        let mut used = used.map(|used| used.effect);
        report = if let Some(other) =
            used.find(|other| self.module_of(*other) == self.module_of(effect))
        {
            let other = self.text(other.name);
            report.note(format!(
                "`{name}` uses `{other}`: write `{other}.{name}(...)`"
            ))
        } else {
            report.note(format!(
                "it uses no effect of this module: write `{}(...)`",
                self.item_text(function)
            ))
        };
        if let Some(declared) = self.context.effect(effect)
            && declared.operations.len() <= LISTED
        {
            let operations = declared.operations.iter();
            let operations = operations.map(|operation| format!("`{}`", self.text(operation.name)));
            let operations: Vec<_> = operations.collect();
            let (what, are) = if operations.len() == 1 {
                ("operation", "is")
            } else {
                ("operations", "are")
            };
            let listed = headline::listed(&operations);
            report = report.note(format!("the {what} of `{owner}` {are} {listed}"));
        }
        let error = self.report(report);
        Err(self.poison(error))
    }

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
        report = self.with_call_of_trait(report, ty, function.name, CalledOn::Type);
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

    fn signature_of(&self, function: ItemId) -> Option<&FunctionSignature> {
        let signature = (self.context.signatures)(function)?;
        if let SignatureKind::Function(function) = &signature.kind {
            return Some(function);
        }
        None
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
