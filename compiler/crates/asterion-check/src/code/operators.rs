//! Operators. On types that are not built in, they call functions of traits (TYP-23).

use std::mem;

use asterion_diag::{Hint, Report};
use asterion_resolve::{
    BinaryOperator, Expr, ExprId, Item, Literal, Primitive, Sign, TextPart, UnaryOperator,
};
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::checked::Use;
use crate::checker::Checker;
use crate::code::literals::generic::Written;
use crate::context::Context;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::VariableKind;

/// Something that a type has to support.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Demand {
    ability: Ability,
    ty: TyId,
    /// The expression with the operator.
    id: ExprId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ability {
    /// With the function of a trait in the prelude that does it.
    Arithmetic(TraitFunction),
    Negation,
    Equality,
    Order,
    /// Being written as text for people.
    Display,
}

/// A function of a trait in the prelude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TraitFunction {
    of: &'static str,
    name: &'static str,
}

impl TraitFunction {
    const fn new(of: &'static str, name: &'static str) -> Self {
        Self { of, name }
    }
}

impl Checker<'_, '_> {
    pub(crate) fn binary(
        &mut self,
        id: ExprId,
        operator: BinaryOperator,
        left: ExprId,
        right: ExprId,
    ) -> TyId {
        let ability = match operator {
            BinaryOperator::Or | BinaryOperator::And => {
                let want = self.want_bool(Because::Logic);
                self.expr(left, Some(want));
                self.expr(right, Some(want));
                return want.ty;
            }
            BinaryOperator::Range | BinaryOperator::RangeInclusive => {
                return self.range(id, operator, [left, right]);
            }
            BinaryOperator::Equal | BinaryOperator::NotEqual => Ability::Equality,
            BinaryOperator::Less
            | BinaryOperator::LessOrEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterOrEqual => Ability::Order,
            BinaryOperator::Add => Ability::Arithmetic(TraitFunction::new("Add", "add")),
            BinaryOperator::Subtract => Ability::Arithmetic(TraitFunction::new("Sub", "sub")),
            BinaryOperator::Multiply => Ability::Arithmetic(TraitFunction::new("Mul", "mul")),
            BinaryOperator::Divide => Ability::Arithmetic(TraitFunction::new("Div", "div")),
            BinaryOperator::Remainder => Ability::Arithmetic(TraitFunction::new("Rem", "rem")),
        };
        let mut ty = self.expr(left, None);
        if let Ability::Arithmetic(_) = ability {
            ty = self.plain(left, ty);
        }
        if self.unifier.kind(ty).is_none()
            && let Err(error) = self.demand(Demand { ability, ty, id })
        {
            // One message is enough, so the right side may be anything.
            self.expr(right, None);
            return error;
        }
        let because = Because::Left(left);
        self.expr(right, Some(Want { ty, because }));
        self.note_zero_divisor(operator, right, ty, self.node(id));
        self.note_calculation(operator, [left, right], ty, self.node(id));
        self.demands.push(Demand { ability, ty, id });
        match ability {
            Ability::Arithmetic(_) | Ability::Negation | Ability::Display => ty,
            Ability::Equality | Ability::Order => self.unifier.types.primitive(Primitive::Bool),
        }
    }

    /// `a..b` and `a..=b`, which call a function in the prelude.
    // [EXP-19]
    fn range(&mut self, id: ExprId, operator: BinaryOperator, [left, right]: [ExprId; 2]) -> TyId {
        let node = self.node(id);
        let ty = self.expr(left, None);
        let ty = self.plain(left, ty);
        // Code that never has a value fits everywhere (TYP-04), and nothing after it runs.
        let never = self.unifier.is(ty, Primitive::Never).then_some(ty);
        let because = Because::Left(left);
        let ty = if never.is_some() {
            self.expr(right, None)
        } else {
            self.expr(right, Some(Want { ty, because }))
        };
        let is_possible = match self.unifier.get(ty) {
            // Whether a named type is `Date` of the library (TYP-100) is said by the function in the
            // prelude, whose trait only the library can give to a type.
            Ty::Primitive(Primitive::Never) | Ty::Error(_) | Ty::Named(..) => true,
            Ty::Primitive(primitive) => primitive.integer_range().is_some(),
            Ty::Variable(_) => self.unifier.kind(ty) != Some(VariableKind::Float),
            Ty::Param(parameter) => self.is_whole(*parameter),
            Ty::Array(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_) => false,
        };
        if !is_possible {
            let is_char = matches!(self.unifier.get(ty), Ty::Primitive(Primitive::Char));
            let ty = self.writer().text(ty);
            let message = format!("ranges are for whole numbers and days, and not for `{ty}`");
            let report = Report::new(SpecRule::EXP_19, self.place(node), message);
            let advice = "compare with both ends, as in `'a' <= letter && letter <= 'z'`";
            let error = self.report(if is_char { report.note(advice) } else { report });
            return self.poison(error);
        }
        if let Some(never) = never {
            return never;
        }
        let Some(item) = self.context.range(operator) else {
            return self.fail_broken(node, "the prelude has no ranges");
        };
        let function = match self.function(id, item, node) {
            Ok(function) => function,
            Err(error) => return error,
        };
        if let Some(from) = function.parameters.first() {
            self.expect(ty, Want { ty: *from, because }, node);
        }
        function.result
    }

    /// `"${a} and ${b}"`, or one of the values in it.
    // [EXP-28]
    pub(crate) fn text_with_values(&mut self, id: ExprId) -> TyId {
        let content = &self.body.expressions[id].content;
        if let Expr::Text(parts) = content {
            for part in parts {
                if let TextPart::Value(value) = part {
                    self.expr(*value, None);
                }
            }
        }
        if let Expr::Display(value) = content {
            let (ability, ty) = (Ability::Display, self.expr(*value, None));
            let ty = self.plain(*value, ty);
            self.demands.push(Demand { ability, ty, id });
        }
        self.unifier.types.primitive(Primitive::String)
    }

    pub(crate) fn unary(&mut self, id: ExprId, operator: UnaryOperator, operand: ExprId) -> TyId {
        match operator {
            UnaryOperator::Not => {
                let want = self.want_bool(Because::Logic);
                self.expr(operand, Some(want))
            }
            UnaryOperator::Negate => {
                // [GRM-17]
                let ty = if let Expr::Literal(literal) = self.body.expressions[operand].content {
                    let ty =
                        self.literal(literal, Sign::Minus, self.node(id), Written::Here(operand));
                    self.record_expr(operand, ty);
                    if matches!(literal, Literal::Integer { .. } | Literal::Float { .. }) {
                        // Whether the type has negative numbers is part of the range check.
                        return ty;
                    }
                    ty
                } else {
                    let ty = self.expr(operand, None);
                    self.plain(operand, ty)
                };
                let ability = Ability::Negation;
                self.demands.push(Demand { ability, ty, id });
                ty
            }
        }
    }

    pub(crate) fn want_bool(&mut self, because: Because) -> Want {
        Want {
            ty: self.unifier.types.primitive(Primitive::Bool),
            because,
        }
    }

    /// Checks operators whose types were not known at first.
    pub(crate) fn check_demands(&mut self) {
        for demand in mem::take(&mut self.demands) {
            if self.demand(demand).is_ok() {
                self.use_trait(demand);
                self.note_what_is_given_back(demand);
            }
        }
    }

    /// Notes which function of a trait an operator calls. Whether the type implements the trait is
    /// checked together with all other calls.
    fn use_trait(&mut self, Demand { ability, ty, id }: Demand) {
        if !has_traits(self.unifier.get(ty)) {
            return;
        }
        let Some(item) = ability.function(&self.context) else {
            self.broken(
                self.node(id),
                "the trait of this operator is not known here",
            );
            return;
        };
        let used = Use {
            item,
            arguments: [ty].into(),
            evidence: Box::default(),
            node: self.node(id),
        };
        self.record_function(id, used);
    }

    /// An operator for numbers that are built in makes a new number, and a comparison or a text
    /// cannot hold what it reads. Only arithmetic of another type can give an operand back, so only
    /// there a `local` operand would be kept (MODE-05).
    fn note_what_is_given_back(&mut self, Demand { ability, ty, id }: Demand) {
        let gives_back = match ability {
            Ability::Arithmetic(_) | Ability::Negation => has_traits(self.unifier.get(ty)),
            Ability::Equality | Ability::Order | Ability::Display => false,
        };
        if gives_back {
            self.found.passed.gives_back.insert(id);
        }
    }

    /// The trait that a type of the program would need for a calculation and does not implement.
    /// That is said right away, so that nothing else is said about what the calculation gives.
    fn missing_arithmetic(&mut self, ability: Ability, ty: TyId) -> Option<&'static str> {
        let Ability::Arithmetic(function) = ability else {
            return None;
        };
        let is_known = has_traits(self.unifier.get(ty)) && self.unifier.variables_in(ty).is_empty();
        (is_known && !self.implements(ty, function.of)).then_some(function.of)
    }

    /// What to call instead of an operator that a type does not have, if its functions say so with
    /// `/// also: add` (MOD-32).
    fn instead_of_operator(&self, ability: Ability, ty: TyId) -> Option<String> {
        let Ability::Arithmetic(function) = ability else {
            return None;
        };
        if matches!(self.unifier.get(ty), Ty::Primitive(Primitive::Char)) {
            return Some(
                "calculate with the number of the character, `character.code()`; \
                 `Char.from_code(number)` gives the character of one"
                    .to_owned(),
            );
        }
        let calls = self.calls_for(ty, function.name);
        (!calls.is_empty()).then(|| format!("write {}", asterion_resolve::either(&calls)))
    }

    /// The place that `a += b` changes, as it is written, if it is short.
    fn changed_place(&self, id: ExprId) -> Option<String> {
        let Expr::Binary { left, .. } = self.body.expressions[id].content else {
            return None;
        };
        let Expr::Current(place) = self.body.expressions[left].content else {
            return None;
        };
        self.written_place(place)
    }

    /// A variable or a field of one as it is written, such as `state.items`.
    pub(crate) fn written_place(&self, mut place: ExprId) -> Option<String> {
        let mut fields = String::new();
        while let Expr::Field { value, name } = self.body.expressions[place].content {
            fields = format!(".{}{fields}", self.text(name));
            place = value;
        }
        let Expr::Local(local) = self.body.expressions[place].content else {
            return None;
        };
        let name = self.text(self.written_name(local)?);
        Some(format!("{name}{fields}"))
    }

    /// Reports an operator that does not work for a type, and returns the type of the error.
    fn demand(&mut self, Demand { ability, ty, id }: Demand) -> Result<(), TyId> {
        let missing = self.missing_arithmetic(ability, ty);
        let content = self.unifier.get(ty);
        if is_possible(ability, content, missing) {
            return Ok(());
        }
        let name = self.writer().text(ty);
        let own = self.context.program().item(self.item);
        let rule = if own.is_some_and(Item::is_derived) {
            SpecRule::TYP_25
        } else if ability == Ability::Display {
            SpecRule::EXP_28
        } else {
            SpecRule::TYP_23
        };
        let (before, after) = match ability {
            Ability::Arithmetic(_) => ("calculate with", ""),
            Ability::Negation => ("negate", ""),
            Ability::Equality => ("compare", ""),
            Ability::Order => ("order", ""),
            Ability::Display => ("turn", " into text"),
        };
        let message = format!("it is not possible to {before} values of type `{name}`{after}");
        let is_text = matches!(content, Ty::Primitive(Primitive::String));
        let adds = ability == Ability::Arithmetic(TraitFunction::new("Add", "add"));
        let mut report = Report::new(rule, self.place(self.node(id)), message);
        let is_named = matches!(content, Ty::Named(..));
        let implement = missing.map(|of| {
            if is_named {
                format!(
                    "`{name}` does not implement `{of}`: write `impl {of} for {name}` to allow it"
                )
            } else {
                format!("only numbers and types that implement `{of}` can do that")
            }
        });
        let wrapped = implement.as_ref().and_then(|_| self.advice_for_wrapped(ty));
        let advice = wrapped.or_else(|| self.instead_of_operator(ability, ty));
        if let Some(advice) = advice.or(implement) {
            report = report.note(advice);
        }
        if is_text && adds {
            let place = self.changed_place(id);
            report = report.hint(Hint {
                message: place.map_or_else(
                    || "to join text, write `\"${a}${b}\"`".to_owned(),
                    |place| format!("to add to a text, write `{place} = \"${{{place}}}...\"`"),
                ),
                edits: Vec::new(),
            });
        }

        let error = self.report(report);
        Err(self.poison(error))
    }
}

/// Whether values of the type `content` have the ability, where `missing` is the trait of the ability
/// that the type does not implement.
fn is_possible(ability: Ability, content: &Ty, missing: Option<&str>) -> bool {
    match content {
        Ty::Named(..) | Ty::Tuple(_) | Ty::Array(_) if missing.is_some() => false,
        // Whether a type of the program implements the trait is checked later.
        Ty::Error(_)
        | Ty::Primitive(Primitive::Never)
        | Ty::Named(..)
        | Ty::Param(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Array(_) => true,
        Ty::Primitive(primitive) => ability.is_supported_by(*primitive),
        Ty::Function(_) | Ty::Row(_) | Ty::Effect(..) | Ty::Shared(_) | Ty::Variable(_) => false,
    }
}

/// Whether operators on this type call functions of traits.
fn has_traits(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Named(..) | Ty::Param(_) | Ty::Associated(_) | Ty::Tuple(_) | Ty::Array(_)
    )
}

impl Ability {
    /// The function of a trait in the prelude that the operator calls.
    fn function(self, context: &Context<'_>) -> Option<ItemId> {
        let TraitFunction { of, name } = match self {
            Self::Equality => TraitFunction::new("Eq", "eq"),
            Self::Order => TraitFunction::new("Ord", "compare"),
            Self::Negation => TraitFunction::new("Neg", "neg"),
            Self::Display => TraitFunction::new("Display", "display"),
            Self::Arithmetic(function) => function,
        };
        context.function_in_prelude(of, name)
    }

    fn is_supported_by(self, ty: Primitive) -> bool {
        match self {
            Self::Arithmetic(_) => ty.is_number(),
            Self::Negation => {
                let range = ty.integer_range();
                ty.is_float() || range.is_some_and(|range| *range.start() < 0)
            }
            Self::Equality => ty != Primitive::Never,
            Self::Display => !matches!(ty, Primitive::Never | Primitive::Unit),
            Self::Order => ty.is_number() || matches!(ty, Primitive::Char | Primitive::String),
        }
    }
}
