//! Checked and saturating arithmetic of whole numbers (TYP-43).

use asterion_core::{
    BuiltIn, CheckedOperation, Integer, Number, SaturatingOperation, Ty, WholeOperation,
};
use asterion_mir::{
    Class, Compared, Comparison, LabelId, LocalId, Operator, Statement, Unfit, Value,
};

use crate::code::expressions;
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::types;

impl Lowering<'_, '_> {
    /// Checked and saturating arithmetic, which gives `None` or the end of the type when the result
    /// does not fit (TYP-43).
    pub(super) fn bounded_built_in(
        &mut self,
        function: BuiltIn,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let left = values
            .first()
            .ok_or(Problem::Broken("a number without another"))?;
        let right = values
            .get(1)
            .ok_or(Problem::Broken("a number without another"))?;
        let BuiltIn::Whole(operation, integer) = function else {
            return Err(Problem::Broken("a function that is not checked arithmetic"));
        };
        match operation {
            WholeOperation::Checked(operation) => {
                self.checked_arithmetic(operation, integer, left.local, right.local)
            }
            WholeOperation::Saturating(operation) => {
                self.saturating_arithmetic(operation, integer, left.local, right.local)
            }
            WholeOperation::Wrapping(_) | WholeOperation::Pow | WholeOperation::TryPow => {
                Err(Problem::Broken("a function that is not checked arithmetic"))
            }
        }
    }

    /// `a op b`, as `Some` or `None` when the result does not fit.
    fn checked_arithmetic(
        &mut self,
        operation: CheckedOperation,
        integer: Integer,
        left: LocalId,
        right: LocalId,
    ) -> Lowered<Valued> {
        let element = expressions::number_ty(Number::Integer(integer));
        let option = self.option_type(element.clone())?;
        let some = self.context.fields_of(&option, Some("Some"))?.tag;
        let none_tag = self.context.fields_of(&option, Some("None"))?.tag;
        let none = self.context.empty_variant(none_tag)?;
        let result = self.local_of("checked", &option)?;
        self.emit(Statement::Declare(result));
        let label = self.label();
        let value = self.local_of("value", &element)?;
        let arithmetic = Value::Arithmetic {
            operator: checked_operator(operation),
            number: types::number_type(Number::Integer(integer)),
            left,
            right,
            unfit: Unfit::Stops,
        };
        let (body, ()) = self.block(|this| {
            this.emit(Statement::Let(value, arithmetic));
            let stopped = this.local("stopped", Class::Number)?;
            let signal = this.local("signal", Class::Number)?;
            let (then, ()) = this.block(|inner| {
                let none = inner.assign("none", option.clone(), Value::Static(none))?;
                inner.emit(Statement::Set(result, none.local));
                inner.emit(Statement::Break(label));
                Ok(())
            })?;
            this.emit(Statement::Stopped {
                value: stopped,
                signal,
                then,
            });
            let made = Value::New {
                tag: some,
                fields: vec![value],
            };
            let some = this.assign("some", option.clone(), made)?;
            this.emit(Statement::Set(result, some.local));
            Ok(())
        })?;
        self.emit(Statement::Labeled(label, body));
        Ok(Valued {
            local: result,
            ty: option,
        })
    }

    /// `a op b`, or the end of the type that the result is beyond.
    fn saturating_arithmetic(
        &mut self,
        operation: SaturatingOperation,
        integer: Integer,
        left: LocalId,
        right: LocalId,
    ) -> Lowered<Valued> {
        let element = expressions::number_ty(Number::Integer(integer));
        let result = self.local_of("saturated", &element)?;
        self.emit(Statement::Declare(result));
        let label = self.label();
        let value = self.local_of("value", &element)?;
        let arithmetic = Value::Arithmetic {
            operator: saturating_operator(operation),
            number: types::number_type(Number::Integer(integer)),
            left,
            right,
            unfit: Unfit::Stops,
        };
        let (body, ()) = self.block(|this| {
            this.emit(Statement::Let(value, arithmetic));
            let stopped = this.local("stopped", Class::Number)?;
            let signal = this.local("signal", Class::Number)?;
            let clamp = Saturate {
                operation,
                integer,
                left,
                right,
                result,
                label,
            };
            let (then, ()) = this.block(|inner| inner.saturate(clamp))?;
            this.emit(Statement::Stopped {
                value: stopped,
                signal,
                then,
            });
            this.emit(Statement::Set(result, value));
            Ok(())
        })?;
        self.emit(Statement::Labeled(label, body));
        Ok(Valued {
            local: result,
            ty: element,
        })
    }

    /// Sets the result to the end of the type that the overflow went beyond, and leaves the block.
    fn saturate(&mut self, sat: Saturate) -> Lowered<()> {
        let (low, high) = clamp_bits(sat.integer);
        if !is_signed(sat.integer) {
            let bits = match sat.operation {
                SaturatingOperation::Subtract => low,
                SaturatingOperation::Add | SaturatingOperation::Multiply => high,
            };
            self.set_clamped(sat.result, bits, sat.integer)?;
            self.emit(Statement::Break(sat.label));
            return Ok(());
        }
        let condition = self.saturate_condition(sat.operation, sat.integer, sat.left, sat.right)?;
        let (then, ()) = self.block(|this| {
            this.set_clamped(sat.result, high, sat.integer)?;
            this.emit(Statement::Break(sat.label));
            Ok(())
        })?;
        let (otherwise, ()) = self.block(|this| {
            this.set_clamped(sat.result, low, sat.integer)?;
            this.emit(Statement::Break(sat.label));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition,
            then,
            otherwise,
        });
        Ok(())
    }

    /// Whether the overflow of a signed operation went above the type instead of below it.
    fn saturate_condition(
        &mut self,
        operation: SaturatingOperation,
        integer: Integer,
        left: LocalId,
        right: LocalId,
    ) -> Lowered<LocalId> {
        if !matches!(operation, SaturatingOperation::Multiply) {
            let operator = match operation {
                SaturatingOperation::Add => Comparison::GreaterOrEqual,
                SaturatingOperation::Subtract => Comparison::Less,
                SaturatingOperation::Multiply => return Err(Problem::Broken("a multiplication")),
            };
            return self.signed_zero_compare(operator, integer, right);
        }
        let left_negative = self.signed_zero_compare(Comparison::Less, integer, left)?;
        let right_negative = self.signed_zero_compare(Comparison::Less, integer, right)?;
        let equal = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Word,
            left: left_negative,
            right: right_negative,
        };
        Ok(self.assign("same_sign", Ty::Bool, equal)?.local)
    }

    /// `value operator 0` for a signed number type.
    fn signed_zero_compare(
        &mut self,
        operator: Comparison,
        integer: Integer,
        value: LocalId,
    ) -> Lowered<LocalId> {
        let number = types::number_type(Number::Integer(integer));
        let zero = self
            .assign("zero", Ty::Integer(integer), Value::Number(0))?
            .local;
        let compared = Value::Compare {
            operator,
            compared: Compared::Number(number),
            left: value,
            right: zero,
        };
        Ok(self.assign("compared", Ty::Bool, compared)?.local)
    }

    /// Gives the result the end of its type.
    fn set_clamped(&mut self, result: LocalId, bits: u64, integer: Integer) -> Lowered<()> {
        let ty = Ty::Integer(integer);
        let value = self.assign("clamped", ty, Value::Number(bits))?;
        self.emit(Statement::Set(result, value.local));
        Ok(())
    }
}

/// The overflow clamp of a saturating operation.
#[derive(Debug, Clone, Copy)]
struct Saturate {
    operation: SaturatingOperation,
    integer: Integer,
    left: LocalId,
    right: LocalId,
    result: LocalId,
    label: LabelId,
}

/// Whether a whole-number type has a sign.
fn is_signed(integer: Integer) -> bool {
    matches!(
        integer,
        Integer::I8 | Integer::I16 | Integer::I32 | Integer::I64
    )
}

/// The two ends of a whole-number type, as words.
fn clamp_bits(integer: Integer) -> (u64, u64) {
    let (low, high) = integer.range();
    let bits = |value: i128| {
        if let Ok(value) = i64::try_from(value) {
            value.cast_unsigned()
        } else {
            u64::try_from(value).unwrap_or_default()
        }
    };
    (bits(low), bits(high))
}

/// The calculation of a checked operation.
fn checked_operator(operation: CheckedOperation) -> Operator {
    match operation {
        CheckedOperation::Add => Operator::Add,
        CheckedOperation::Subtract => Operator::Subtract,
        CheckedOperation::Multiply => Operator::Multiply,
        CheckedOperation::Divide => Operator::Divide,
        CheckedOperation::Remainder => Operator::Remainder,
    }
}

/// The calculation of a saturating operation.
fn saturating_operator(operation: SaturatingOperation) -> Operator {
    match operation {
        SaturatingOperation::Add => Operator::Add,
        SaturatingOperation::Subtract => Operator::Subtract,
        SaturatingOperation::Multiply => Operator::Multiply,
    }
}
