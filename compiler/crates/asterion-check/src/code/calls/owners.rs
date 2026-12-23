//! Which functions of a module can be called with the name of a type or an effect before the dot,
//! as in `Duration.seconds(5)` and `Files.read_text(path)` (EXP-40).

use asterion_diag::{ErrorReported, Report};
use asterion_resolve::{ExprId, FunctionSignature, SignatureKind};
use asterion_span::{ItemId, NodeId, UnorderedSet};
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
    /// `Files.read_text`, where `function` is in the module that declares `effect` and is no
    /// operation of it: it has to use the effect.
    pub(crate) fn function_of_effect(
        &mut self,
        id: ExprId,
        effect: ItemId,
        function: ItemId,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        if self.uses(function, effect) || self.gives_effect(function, effect) {
            return self.function(id, function, node);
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

    /// Whether a function of a module takes or gives a value of the type `ty`, also inside of
    /// another type, as `parse(text: String) -> Option[Duration]` does for `Duration`.
    pub(crate) fn takes_or_gives(&mut self, function: ItemId, ty: TyId) -> bool {
        let Some(types) = self.types_of(function) else {
            // What is wrong with the function is reported where it is declared.
            return true;
        };
        let mut left = types;
        let mut seen = UnorderedSet::default();
        while let Some(part) = left.pop() {
            if !seen.insert(part) {
                continue;
            }
            let content = self.unifier.get(part);
            if self.is_same_type(part, ty) {
                return true;
            }
            match content {
                // What a function can do is not what it takes or gives.
                Ty::Row(_) => {}
                Ty::Error(_) => return true,
                Ty::Primitive(_)
                | Ty::Array(_)
                | Ty::Named(..)
                | Ty::Param(_)
                | Ty::Associated(_)
                | Ty::Tuple(_)
                | Ty::Function(_)
                | Ty::Effect(..)
                | Ty::Variable(_) => left.extend(content.parts()),
            }
        }
        false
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
        let result = result.filter(|ty| self.homes(*ty).contains(&function.file));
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
    fn alike_for(&mut self, function: ItemId, ty: TyId) -> Option<ItemId> {
        let name = self.text(function.name);
        let modules = self.context.program().modules;
        let given = self.context.program().all_given(modules.place_of(function));
        let alike: Vec<ItemId> = given
            .iter()
            .filter(|given| {
                methods::is_function(&given.item.kind) && given.is_for(self.item.file, modules)
            })
            .map(|given| given.item.id)
            .filter(|item| {
                let other = self.text(item.name);
                other
                    .strip_prefix(&name)
                    .is_some_and(|rest| rest.starts_with('_'))
            })
            .collect();
        let mut fitting = alike.into_iter();
        fitting.find(|item| self.takes_or_gives(*item, ty))
    }

    /// Whether the signature of a function lists an effect.
    fn uses(&self, function: ItemId, effect: ItemId) -> bool {
        let Some(function) = self.signature_of(function) else {
            return true;
        };
        let row = &function.effects;
        row.error.is_some() || row.effects.iter().any(|used| used.effect == effect)
    }

    /// Whether what a function gives has an effect in its type, as the `Stream` of `Files.lines` has
    /// `Files`: whoever uses it needs the effect then.
    // [EXP-62]
    fn gives_effect(&mut self, function: ItemId, effect: ItemId) -> bool {
        let types = self.types_of(function);
        let mut left: Vec<TyId> = types
            .and_then(|types| types.last().copied())
            .into_iter()
            .collect();
        while let Some(part) = left.pop() {
            let content = self.unifier.get(part);
            if matches!(content, Ty::Effect(found, _) if *found == effect) {
                return true;
            }
            left.extend(content.parts());
        }
        false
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

    /// Whether two types are the same without what is in their brackets.
    pub(crate) fn is_same_type(&self, one: TyId, other: TyId) -> bool {
        match (self.unifier.get(one), self.unifier.get(other)) {
            (Ty::Named(one, _), Ty::Named(other, _)) => one == other,
            (Ty::Primitive(one), Ty::Primitive(other)) => one == other,
            (Ty::Array(_), Ty::Array(_)) => true,
            (_, _) => false,
        }
    }

    /// The name of a type without what is in its brackets.
    fn head(&self, ty: TyId) -> String {
        if let Ty::Named(item, _) = self.unifier.get(ty) {
            return self.text(item.name);
        }
        if let Ty::Array(_) = self.unifier.get(ty) {
            return "Array".to_owned();
        }
        self.writer().text(ty)
    }

    /// The path of the module of a function, such as `std/clock`.
    fn module_of(&self, function: ItemId) -> String {
        let path = self.context.program().modules.path_to(function);
        path.unwrap_or_default()
    }
}
