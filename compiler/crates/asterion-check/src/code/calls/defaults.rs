//! Default values of parameters: what a call that leaves a parameter out gives it, the check of
//! a default against the type of its parameter, and functions with defaults as values (EXP-08).

use asterion_resolve::{
    DefaultValue, ExprId, Literal, ParameterDefault, Primitive, TypeDefinition,
};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checked::Defaulted;
use crate::checker::Checker;
use crate::code::calls::Callable;
use crate::found::DefaultsAt;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// Notes the parameters of a call that get their default value, so that the call is made with
    /// them.
    pub(super) fn record_defaults(&mut self, call: ExprId, callable: &Callable, left: &[usize]) {
        let defaulted: Vec<_> = left
            .iter()
            .filter_map(|position| {
                Some(Defaulted {
                    position: *position,
                    value: callable.default_of(*position)?,
                    ty: *callable.parameters.get(*position)?,
                })
            })
            .collect();
        if !defaulted.is_empty() {
            self.found.defaults.push(DefaultsAt {
                call,
                defaulted: defaulted.into(),
            });
        }
    }

    /// Reports the use of a function with a default value as a value, as in `items.map(format)`:
    /// its type would have to name the parameters that have one.
    pub(super) fn refuse_defaults_of_value(&mut self, callable: &Callable, node: NodeId) {
        if !callable.has_defaults() {
            return;
        }
        let message = "a function with default values can only be called, because a value of it \
                       would need every argument; write a closure that calls it, as in \
                       `fn(x) f(x)`";
        self.fail(SpecRule::EXP_08, node, message);
    }

    /// Reports a default value that is not a value of the type of its parameter.
    pub(crate) fn check_default(&mut self, default: ParameterDefault, ty: TyId) {
        let ty = self.unifier.resolve(ty);
        let fits = match self.unifier.get(ty).clone() {
            Ty::Error(_) => return,
            Ty::Array(_) => default.value == DefaultValue::Empty,
            Ty::Primitive(primitive) => fits_primitive(default.value, primitive),
            Ty::Named(item, _) if default.value == DefaultValue::Empty => {
                self.context.list().is_some_and(|list| list.item == item)
            }
            Ty::Named(item, _) => self.is_plain_variant(default.value, item),
            Ty::Variable(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..) => false,
        };
        if !fits {
            let ty = self.writer().text(ty);
            let message = match default.value {
                DefaultValue::Variant(name) => format!(
                    "`{}` is not a variant without fields of `{ty}`",
                    self.text(name)
                ),
                DefaultValue::Caller => {
                    format!(
                        "`caller` gives the place of the call as a `String`, but this is `{ty}`"
                    )
                }
                DefaultValue::Literal(_) | DefaultValue::Negative(_) | DefaultValue::Empty => {
                    format!("this default value is not a value of `{ty}`")
                }
            };
            self.fail(SpecRule::EXP_08, default.node, message);
        }
    }

    fn is_plain_variant(&self, value: DefaultValue, item: asterion_span::ItemId) -> bool {
        let DefaultValue::Variant(name) = value else {
            return false;
        };
        let Some(declared) = self.context.declared(item) else {
            return false;
        };
        let TypeDefinition::Sum(variants) = declared.definition else {
            return false;
        };
        variants.iter().any(|variant| {
            variant.name == name && variant.payload == asterion_resolve::Payload::Nothing
        })
    }
}

/// Whether a literal or `caller` is a value of `primitive`.
fn fits_primitive(value: DefaultValue, primitive: Primitive) -> bool {
    let is_signed = primitive
        .integer_range()
        .is_some_and(|range| *range.start() < 0);
    match value {
        DefaultValue::Caller => primitive == Primitive::String,
        DefaultValue::Variant(_) | DefaultValue::Empty => false,
        DefaultValue::Literal(literal) => fits_literal(literal, primitive),
        DefaultValue::Negative(literal) => {
            (is_signed || primitive.is_float()) && fits_literal(literal, primitive)
        }
    }
}

fn fits_literal(literal: Literal, primitive: Primitive) -> bool {
    match literal {
        Literal::Bool(_) => primitive == Primitive::Bool,
        Literal::Char(_) => primitive == Primitive::Char,
        Literal::String(_) => primitive == Primitive::String,
        Literal::Integer { value, suffix } => {
            let fits = primitive
                .integer_range()
                .is_some_and(|range| range.contains(&i128::from(value)));
            suffix.map_or(fits || primitive.is_float(), |suffix| {
                suffix == primitive && fits
            })
        }
        Literal::Float { suffix, .. } => {
            primitive.is_float() && suffix.is_none_or(|suffix| suffix == primitive)
        }
    }
}
