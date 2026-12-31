//! The trait that makes the values of a text with a tag, as `from ToSql` in
//! `fn sql(text: Array[String], values: Array[SqlPart] from ToSql)` (EXP-29).

use asterion_resolve::{Argument, ExprId, Parameter, Primitive, SignatureKind, ValuesFrom};
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::Call;
use crate::traits::functions;
use crate::types::mismatch::Want;
use crate::types::ty::{Ty, TyId};
use crate::types::written::{self, Source, Written};

impl Checker<'_, '_> {
    /// A value in `sql"${id}"`. It goes through the function of the trait that the tag names for its
    /// values, or is a value of the type that the tag takes.
    // [EXP-29]
    pub(crate) fn embedded(&mut self, id: ExprId, value: ExprId, want: Option<Want>) -> TyId {
        let Some(makes) = self.makes_values else {
            self.found.passed.stored.insert(value);
            return self.expr(value, want);
        };
        let node = self.node(id);
        let callable = match self.function(id, makes, node) {
            Ok(callable) => callable,
            Err(error) => {
                self.expr(value, None);
                return error;
            }
        };
        let label = None;
        let arguments = [Argument { label, value, node }];
        let call = Call {
            id,
            arguments: &arguments,
            want,
            taken: 0,
        };
        self.finish_call(call, &callable)
    }

    /// The function that makes the values of a text with the tag `tag`.
    pub(super) fn makes_values(&self, tag: ItemId) -> Option<ItemId> {
        let SignatureKind::Function(function) = &(self.context.signatures)(tag)?.kind else {
            return None;
        };
        let from = function.parameters.iter().find_map(|it| it.values_from)?;
        self.function_for_values(from.of.ok()?)
    }

    /// The one function of a trait that every implementation has to have, if it takes `self` alone.
    fn function_for_values(&self, of: ItemId) -> Option<ItemId> {
        let declared = self.context.declared_trait(of)?;
        let mut needed = declared.members.iter().filter(|member| !member.has_body);
        let only = needed.next().filter(|_| needed.next().is_none())?;
        let signature = (self.context.signatures)(only.item)?;
        let SignatureKind::Function(function) = &signature.kind else {
            return None;
        };
        let takes_self = functions::takes_self(only.item, &self.context)
            && function.parameters.len() == 1
            && signature.generics.len() == 1;
        takes_self.then_some(only.item)
    }

    /// Checks what a parameter has beside its type.
    pub(crate) fn check_beside_type(&mut self, parameter: &Parameter, ty: TyId) {
        if let Some(default) = parameter.default {
            self.check_default(default, ty);
        }
        if let Some(from) = parameter.values_from {
            self.check_values_from(from, ty);
        }
    }

    /// Reports a trait after `from` whose function cannot make the values that the parameter takes.
    // [EXP-29]
    fn check_values_from(&mut self, from: ValuesFrom, ty: TyId) {
        let Ok(of) = from.of else { return };
        let ty = self.unifier.resolve(ty);
        let element = match self.unifier.get(ty) {
            Ty::Error(_) => return,
            Ty::Array(element) => *element,
            Ty::Primitive(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => {
                let message = "`from` can be used only at a parameter that is an array, as in \
                               `values: Array[SqlPart] from ToSql`";
                self.fail(SpecRule::EXP_29, from.node, message);
                return;
            }
        };
        let name = self.text(of.name);
        let wanted = self.writer().text(element);
        let made = self.function_for_values(of).and_then(|function| {
            let signature = (self.context.signatures)(function)?;
            let SignatureKind::Function(written) = &signature.kind else {
                return None;
            };
            // Whatever type the value has, the result is the same.
            let arguments = [self.unifier.types.primitive(Primitive::Unit)];
            let source = Source::new(signature, &arguments);
            let types = &mut self.unifier.types;
            let types = Written::silent(self.context, function, types, |lowered| {
                written::function_types(lowered, written, source)
            });
            Some(types.result)
        });
        if made.is_some_and(|made| self.unifier.unify(made, element).is_ok()) {
            return;
        }
        let message = format!(
            "`{name}` cannot make the values of this template: it needs one function without a body \
             that takes `self` alone and gives `{wanted}`, as in `fn make(self) -> {wanted}`"
        );
        self.fail(SpecRule::EXP_29, from.node, message);
    }
}
