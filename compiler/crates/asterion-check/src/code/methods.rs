//! Calls with a dot, such as `order.total()` (section 11 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{Argument, ExprId, ItemKind, Visibility};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::Call;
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

impl Checker<'_, '_> {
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

    /// Finds the function `name` in the module that declares the type of the receiver.
    fn method(
        &mut self,
        ty: TyId,
        receiver: ExprId,
        name: Symbol,
        node: NodeId,
    ) -> Result<ItemId, TyId> {
        let text = self.text(name);
        let owner = match self.unifier.get(ty) {
            Ty::Error(_) => return Err(ty),
            Ty::Named(owner, _) => *owner,
            Ty::Variable(_) if self.unifier.kind(ty) == Some(VariableKind::Any) => {
                let message = format!("the type of this has to be known before `.{text}()`");
                return Err(self.needs_type(SpecRule::EXP_39, self.node(receiver), &message));
            }
            Ty::Variable(_) | Ty::Primitive(_) => {
                let what = "functions of types that are built in are";
                return Err(self.fail(SpecRule::EXP_39, node, written::not_supported(what)));
            }
            Ty::Param(_) => {
                let what = "functions of type parameters are";
                return Err(self.fail(SpecRule::EXP_39, node, written::not_supported(what)));
            }
            Ty::Tuple(_) | Ty::Function(..) => {
                let ty = self.writer().text(ty);
                let message = format!("the type `{ty}` has no functions");
                return Err(self.fail(SpecRule::EXP_39, node, message));
            }
        };
        let tree = (self.context.program().trees)(owner.file);
        let is_own = owner.file == self.item.file;
        let is_function =
            |kind: &ItemKind| matches!(kind, ItemKind::Function | ItemKind::ExternFunction);
        let found = tree.named(name).filter(|item| is_function(&item.kind));
        if let Some(item) = found
            && (is_own || item.visibility != Visibility::Private)
        {
            return Ok(item.id);
        }
        let type_name = self.text(owner.name);
        let message = if found.is_some() {
            format!("`{text}` is private to the module of `{type_name}`")
        } else {
            format!("there is no function `{text}` for the type `{type_name}`")
        };
        let mut report = Report::new(SpecRule::EXP_39, self.place(node), message);
        if self.has_field(ty, name) {
            let advice = format!("to call the function in the field, write `(value.{text})(...)`");
            report = report.note(advice);
        } else if found.is_none() {
            let functions = tree.items.iter().filter(|item| {
                is_function(&item.kind) && (is_own || item.visibility != Visibility::Private)
            });
            let names = functions.map(|item| self.text(item.id.name));
            report = asterion_resolve::did_you_mean(report, &text, names);
        }
        let error = self.report(report);
        Err(self.poison(error))
    }
}
