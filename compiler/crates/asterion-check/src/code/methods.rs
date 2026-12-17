//! Calls with a dot, such as `order.total()` (section 11 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{Argument, ExprId, Item, ItemKind};
use asterion_span::{FileId, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::Call;
use crate::traits::calls::Form;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::VariableKind;
use crate::types::written;

/// The parts of a call with a dot (`receiver.name(arguments)`).
#[derive(Clone, Copy)]
pub(crate) struct MethodCall<'arguments> {
    pub(crate) id: ExprId,
    pub(crate) receiver: ExprId,
    pub(crate) name: Symbol,
    pub(crate) arguments: &'arguments [Argument],
}

impl<'arguments> MethodCall<'arguments> {
    pub(crate) fn new(
        id: ExprId,
        receiver: ExprId,
        name: Symbol,
        arguments: &'arguments [Argument],
    ) -> Self {
        Self {
            id,
            receiver,
            name,
            arguments,
        }
    }
}

impl<'program> Checker<'program, '_> {
    // [EXP-39]
    pub(crate) fn method_call(&mut self, call: MethodCall<'_>, want: Option<Want>) -> TyId {
        let MethodCall {
            id,
            receiver,
            name,
            arguments,
        } = call;
        let ty = self.expr(receiver, None);
        let callable = match self.method(ty, receiver, name, self.node(id)) {
            Ok(item) => self.function(id, item, self.node(id)),
            Err(error) => Err(error),
        };
        let callable = match callable {
            Ok(callable) => callable,
            Err(error) => {
                self.check_alone(arguments);
                return error;
            }
        };
        let Some(first) = callable.parameters.first().copied() else {
            let name = self.text(name);
            let message = format!("`{name}` has no parameters, so it cannot be called on a value");
            return self.fail(SpecRule::EXP_39, self.node(id), message);
        };
        let names = callable.names.as_ref();
        let because = Because::Argument {
            function: callable.name,
            parameter: names.and_then(|names| names.first()).copied(),
        };
        self.expect(ty, Want { ty: first, because }, self.node(receiver));
        let call = Call {
            id,
            arguments,
            want,
            taken: 1,
        };
        self.finish_call(call, &callable)
    }

    /// Finds the function `name` in the module that declares the type of the receiver, or in the
    /// traits that the type implements.
    fn method(
        &mut self,
        ty: TyId,
        receiver: ExprId,
        name: Symbol,
        node: NodeId,
    ) -> Result<ItemId, TyId> {
        let text = self.text(name);
        if let Ty::Error(_) = self.unifier.get(ty) {
            return Err(ty);
        }
        if self.unifier.kind(ty) == Some(VariableKind::Any) {
            let message = format!("the type of this has to be known before `.{text}()`");
            return Err(self.needs_type(SpecRule::EXP_39, self.node(receiver), &message));
        }
        if let Some(found) = self.module_function(ty, name) {
            return Ok(found);
        }
        if let Some(found) = self.trait_function(ty, name, Form::Value, node) {
            return found;
        }
        let report = self.no_such_function(ty, name, Form::Value, node);
        let error = self.report(report);
        Err(self.poison(error))
    }

    /// The report about a function that neither the module of a type nor its traits have.
    pub(crate) fn no_such_function(
        &self,
        ty: TyId,
        name: Symbol,
        form: Form,
        node: NodeId,
    ) -> Report {
        let rule = form.rule();
        let report = match *self.unifier.get(ty) {
            Ty::Named(..) | Ty::Primitive(_) => {
                let report = self.missing_function(ty, name, rule, node);
                report.unwrap_or_else(|| self.no_function(ty, name, rule, node))
            }
            Ty::Param(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Error(_)
            | Ty::Variable(_) => self.no_function(ty, name, rule, node),
        };
        if form == Form::Value && self.has_field(ty, name) {
            let text = self.text(name);
            let advice = format!("to call the function in the field, write `(value.{text})(...)`");
            return report.note(advice);
        }
        self.with_advice_about_traits(report, ty, name, form)
    }

    /// The function `name` in the module that declares a type, if code in this file can use it.
    pub(crate) fn module_function(&self, ty: TyId, name: Symbol) -> Option<ItemId> {
        let found = self.function_of_module(self.home(ty)?, name)?;
        found.visible_to(self.item.file).then_some(found.id)
    }

    /// The module with the functions of a type. Types that are built into the language have one in
    /// the standard library (MOD-19).
    fn home(&self, ty: TyId) -> Option<FileId> {
        match *self.unifier.get(ty) {
            Ty::Named(owner, _) => Some(owner.file),
            Ty::Primitive(primitive) => self.context.program().modules.find(&primitive.module()),
            Ty::Param(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Error(_)
            | Ty::Variable(_) => None,
        }
    }

    fn function_of_module(&self, module: FileId, name: Symbol) -> Option<&'program Item> {
        let tree = (self.context.program().trees)(module);
        tree.named(name).filter(|item| is_function(&item.kind))
    }

    /// The report about a function that a type without a module does not have.
    fn no_function(&self, ty: TyId, name: Symbol, rule: SpecRule, node: NodeId) -> Report {
        let is_built_in = matches!(self.unifier.get(ty), Ty::Primitive(_))
            || matches!(self.unifier.kind(ty), Some(kind) if kind != VariableKind::Any);
        let message = if is_built_in && self.traits_with(name, Form::Type).is_empty() {
            written::not_supported("functions of types that are built in are")
        } else {
            let (text, ty) = (self.text(name), self.writer().text(ty));
            format!("there is no function `{text}` for the type `{ty}`")
        };
        Report::new(rule, self.place(node), message)
    }

    /// The report about a function that the module of a type does not have. Returns `None` if the type
    /// has no module.
    fn missing_function(
        &self,
        ty: TyId,
        name: Symbol,
        rule: SpecRule,
        node: NodeId,
    ) -> Option<Report> {
        let module = self.home(ty)?;
        let text = self.text(name);
        let type_name = if let Ty::Named(owner, _) = self.unifier.get(ty) {
            self.text(owner.name)
        } else {
            self.writer().text(ty)
        };
        // One that can be used here would have been found.
        let is_private = self.function_of_module(module, name).is_some();
        let message = if is_private {
            format!("`{text}` is private to the module of `{type_name}`")
        } else {
            format!("there is no function `{text}` for the type `{type_name}`")
        };
        let report = Report::new(rule, self.place(node), message);
        if is_private {
            return Some(report);
        }
        let items = (self.context.program().trees)(module).items.iter();
        let functions =
            items.filter(|item| is_function(&item.kind) && item.visible_to(self.item.file));
        let names = functions.map(|item| self.text(item.id.name));
        Some(asterion_resolve::did_you_mean(report, &text, names))
    }
}

fn is_function(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Function | ItemKind::ExternFunction)
}
