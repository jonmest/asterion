//! Numbers in code for any type of number, such as `number * 2` with `N: Integer` (TYP-85).

use asterion_diag::Report;
use asterion_resolve::{ExprId, ParamId, Primitive, Signature};
use asterion_spec::SpecRule;
use asterion_spec::library::{self, OfTrait};

use crate::checked::Use;
use crate::checker::Checker;
use crate::code::literals::numbers::{self, Number, Value};
use crate::context::Context;
use crate::traits::search;
use crate::types::unify::{OfNumbers, VariableKind};

/// The largest whole number that each type of number has. It is that of `i8`.
const LARGEST: i128 = 127;

/// Where a number is in the code.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Written {
    /// In an expression.
    Here(ExprId),
    /// In a pattern.
    InPattern,
}

/// The type parameters of a declaration that stand for types of numbers.
pub(crate) fn numbers(signature: &Signature, context: &Context<'_>) -> Vec<OfNumbers> {
    let is_of = |position: usize, function: OfTrait| {
        let of = context.prelude_trait(function.of);
        of.is_some_and(|of| search::implements(signature, position, of, context))
    };
    let kind = |position: usize| {
        if is_of(position, library::FLOAT_LITERAL) {
            Some(VariableKind::Float)
        } else if is_of(position, library::WHOLE_LITERAL) {
            Some(VariableKind::Integer)
        } else {
            None
        }
    };
    let found = (0..signature.generics.len()).filter_map(|position| {
        Some(OfNumbers {
            parameter: ParamId::new(position),
            kind: kind(position)?,
        })
    });
    found.collect()
}

impl Checker<'_, '_> {
    /// Whether a type parameter stands only for types of whole numbers.
    pub(crate) fn is_whole(&self, parameter: ParamId) -> bool {
        let of = self.context.prelude_trait("Integer");
        of.is_some_and(|of| {
            search::implements(self.signature, parameter.position(), of, &self.context)
        })
    }

    /// Notes what a number of the type of a type parameter calls, or reports that not every type that
    /// it can be has the number.
    pub(super) fn generic_number(&mut self, number: Number, parameter: ParamId) {
        let mut known = self.unifier.numbers.iter();
        let is_float =
            known.any(|known| known.parameter == parameter && known.kind == VariableKind::Float);
        let name = self.writer().text(number.ty);
        let problem = match number.value {
            Value::Integer(value) if is_float => (!numbers::is_exact(value, Primitive::F32))
                .then(|| "`f32` does not have this whole number".to_owned()),
            Value::Integer(value) if value < 0 => {
                Some("not every type of number has numbers below 0".to_owned())
            }
            Value::Integer(value) => {
                (value > LARGEST).then(|| format!("the largest number of `i8` is {LARGEST}"))
            }
            Value::Float(digits) => {
                let fits = self.text(digits).parse::<f32>();
                let fits = fits.is_ok_and(f32::is_finite);
                (!fits).then(|| "this number is too large for `f32`".to_owned())
            }
        };
        let of = if is_float {
            library::FLOAT_LITERAL
        } else {
            library::WHOLE_LITERAL
        };
        let report =
            |message: String| Report::new(SpecRule::TYP_85, self.place(number.node), message);
        if let Some(problem) = problem {
            let message = format!("this number does not fit every type that `{name}` can be");
            let report = report(message).note(problem);
            self.report(report);
            return;
        }
        let Written::Here(id) = number.written else {
            let message = format!("a pattern cannot compare a value of `{name}` with a number");
            let report = report(message).note("write `if` with `==` instead".to_owned());
            self.report(report);
            return;
        };
        let Some(item) = self.context.function_in_prelude(of.of, of.name) else {
            self.broken(number.node, "the prelude has no numbers");
            return;
        };
        let used = Use {
            item,
            arguments: [number.ty].into(),
            evidence: Box::default(),
            node: number.node,
        };
        self.record_function(id, used);
    }
}
