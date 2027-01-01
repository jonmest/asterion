//! Default values of parameters: what a call that leaves a parameter out gives it, the check of
//! a default against the type of its parameter, and functions with defaults as values (EXP-08).

use asterion_resolve::{
    DefaultValue, ExprId, Literal, ParameterDefault, Primitive, SignatureKind, TypeDefinition,
};
use asterion_span::{ItemId, NodeId, Symbol};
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
                let value = callable.default_of(*position)?;
                Some(Defaulted {
                    position: *position,
                    value,
                    ty: *callable.parameters.get(*position)?,
                    values: self.values_of_tag(value),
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
        let message = "a function with default values cannot be passed as a value; write a closure \
                       that calls it, as in `fn(x) f(x)`";
        self.fail(SpecRule::EXP_08, node, message);
    }

    /// Reports a default value that is not a value of the type of its parameter.
    pub(crate) fn check_default(&mut self, default: ParameterDefault, ty: TyId) {
        let ty = self.unifier.resolve(ty);
        if let DefaultValue::Error(_) = default.value {
            return;
        }
        if let DefaultValue::Constant(_) | DefaultValue::Tagged { .. } = default.value {
            self.check_named_default(default, ty);
            return;
        }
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
            | Ty::Effect(..)
            | Ty::Shared(_) => false,
        };
        if !fits {
            let ty = self.writer().text(ty);
            let message = match default.value {
                DefaultValue::Variant(name) => format!(
                    "`{}` cannot be the default value here: it has to be a variant of `{ty}` \
                     without fields",
                    self.text(name)
                ),
                DefaultValue::Caller => {
                    format!(
                        "`caller` gives the place of the call as a `String`, but this is `{ty}`"
                    )
                }
                DefaultValue::Literal(_)
                | DefaultValue::Negative(_)
                | DefaultValue::Empty
                | DefaultValue::Constant(_)
                | DefaultValue::Tagged { .. }
                | DefaultValue::Error(_) => {
                    format!("this default value does not have the type `{ty}`")
                }
            };
            self.fail(SpecRule::EXP_08, default.node, message);
        }
    }

    /// The type of the values that a tag takes, which a default value has none of.
    fn values_of_tag(&mut self, value: DefaultValue) -> Option<TyId> {
        let DefaultValue::Tagged { tag, .. } = value else {
            return None;
        };
        self.parameters_of(tag)?.get(1).copied()
    }

    /// Checks a default value that is the name of a top-level `let`, or a text with a tag.
    // [EXP-65]
    fn check_named_default(&mut self, default: ParameterDefault, ty: TyId) {
        let node = default.node;
        let found = if let DefaultValue::Constant(item) = default.value {
            self.constant(item, node)
        } else if let DefaultValue::Tagged { tag, text } = default.value
            && let Some(found) = self.type_of_tagged(tag, text, node)
        {
            found
        } else {
            return;
        };
        if self.unifier.error_in(found).is_none() && self.unifier.unify(ty, found).is_err() {
            let (ty, found) = self.writer().both(ty, found);
            let message = format!(
                "this default value has the type `{found}`, but the parameter has the type `{ty}`"
            );
            self.fail(SpecRule::EXP_65, node, message);
        }
    }

    /// The type of a text with a tag. The function of the tag has no effects and no type parameters,
    /// so that it gives the same value for every call.
    fn type_of_tagged(&mut self, tag: ItemId, text: Symbol, node: NodeId) -> Option<TyId> {
        let signature = (self.context.signatures)(tag)?;
        let SignatureKind::Function(declared) = &signature.kind else {
            return None;
        };
        let effects = &declared.effects;
        let is_plain = signature.generics.is_empty()
            && effects.effects.is_empty()
            && effects.variable.is_none();
        let types = self.declared_types(tag)?;
        let takes_text = matches!(&types.parameters[..], [text, values]
            if self.is_array_of_text(*text) && matches!(self.unifier.get(*values), Ty::Array(_)));
        if !is_plain || !takes_text {
            let message = format!(
                "`{}` cannot be the tag of a default value: the function of the tag must have no \
                 effects and no type parameters, as in `fn date(text: Array[String], values: \
                 Array[Never]) -> Date`",
                self.text(tag.name)
            );
            self.fail(SpecRule::EXP_65, node, message);
            return None;
        }
        let text = self.text(text);
        if let Some(problem) = self.problem_of_tagged(tag, Some(&text)) {
            self.fail(problem.rule, node, problem.message);
            return None;
        }
        Some(types.result)
    }

    fn is_array_of_text(&self, ty: TyId) -> bool {
        matches!(self.unifier.get(ty), Ty::Array(element)
            if self.unifier.is(*element, Primitive::String))
    }

    fn is_plain_variant(&self, value: DefaultValue, item: ItemId) -> bool {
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
        DefaultValue::Variant(_)
        | DefaultValue::Empty
        | DefaultValue::Constant(_)
        | DefaultValue::Tagged { .. }
        | DefaultValue::Error(_) => false,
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
