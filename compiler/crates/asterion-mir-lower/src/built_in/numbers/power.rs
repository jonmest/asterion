//! Whole numbers raised to a power (TYP-43).

use asterion_core::{BuiltIn, Integer, Number, Ty, WholeOperation};
use asterion_mir::{
    BitOperator, Block, Class, Compared, Comparison, LabelId, LocalId, Operator, Statement,
    StaticId, Unfit, Value,
};

use crate::code::expressions;
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::types;

impl Lowering<'_, '_> {
    /// `number.pow(exponent)` and `number.try_pow(exponent)`.
    pub(super) fn power_built_in(
        &mut self,
        function: BuiltIn,
        values: &[Valued],
    ) -> Lowered<Valued> {
        let number = values
            .first()
            .ok_or(Problem::Broken("a power without a number"))?;
        let exponent = values
            .get(1)
            .ok_or(Problem::Broken("a power without an exponent"))?;
        let BuiltIn::Whole(operation, integer) = function else {
            return Err(Problem::Broken("a function that is not a power"));
        };
        match operation {
            WholeOperation::Pow => {
                self.panicking_power(integer, number.local()?, exponent.local()?)
            }
            WholeOperation::TryPow => {
                self.checked_power(integer, number.local()?, exponent.local()?)
            }
            WholeOperation::Wrapping(_)
            | WholeOperation::Checked(_)
            | WholeOperation::Saturating(_) => {
                Err(Problem::Broken("a function that is not a power"))
            }
        }
    }

    /// A power that panics if the result does not fit.
    fn panicking_power(
        &mut self,
        integer: Integer,
        number: LocalId,
        exponent: LocalId,
    ) -> Lowered<Valued> {
        let ty = Ty::Integer(integer);
        let result = self.local_of("power", &ty)?;
        self.emit(Statement::Let(result, Value::Number(1)));
        let base = self.local_of("base", &ty)?;
        self.emit(Statement::Let(base, Value::Copy(number)));
        let remaining = self.local_of("exponent", &Ty::Integer(Integer::U32))?;
        self.emit(Statement::Let(remaining, Value::Copy(exponent)));
        let [zero, one, two] = self.power_constants()?;
        let label = self.label();
        let power = Power {
            integer,
            base,
            exponent: remaining,
            result,
            label,
            zero,
            one,
            two,
            overflow: Overflow::Panics,
        };
        let (body, ()) = self.block(|this| this.power_round(&power))?;
        self.emit(Statement::Loop(label, body));
        Ok(Valued::one(result, ty))
    }

    /// A power that gives `None` if the result does not fit.
    fn checked_power(
        &mut self,
        integer: Integer,
        number: LocalId,
        exponent: LocalId,
    ) -> Lowered<Valued> {
        let element = expressions::number_ty(Number::Integer(integer));
        let option = self.option_type(element.clone())?;
        let some = self.context.fields_of(&option, Some("Some"))?.tag;
        let none_tag = self.context.fields_of(&option, Some("None"))?.tag;
        let none = self.context.empty_variant(none_tag)?;
        let result = self.local_of("power", &option)?;
        self.emit(Statement::Declare(result));
        let outer = self.label();
        let (body, ()) = self.block(|this| {
            let value = this.local_of("value", &element)?;
            this.emit(Statement::Let(value, Value::Number(1)));
            let base = this.local_of("base", &element)?;
            this.emit(Statement::Let(base, Value::Copy(number)));
            let remaining = this.local_of("exponent", &Ty::Integer(Integer::U32))?;
            this.emit(Statement::Let(remaining, Value::Copy(exponent)));
            let [zero, one, two] = this.power_constants()?;
            let label = this.label();
            let power = Power {
                integer,
                base,
                exponent: remaining,
                result: value,
                label,
                zero,
                one,
                two,
                overflow: Overflow::Try {
                    result,
                    outer,
                    option: option.clone(),
                    none,
                },
            };
            let (loop_body, ()) = this.block(|inner| inner.power_round(&power))?;
            this.emit(Statement::Loop(label, loop_body));
            let made = Value::New {
                tag: some,
                fields: vec![value],
            };
            let some = this.assign("some", option.clone(), made)?;
            this.emit(Statement::Set(result, some.local()?));
            Ok(())
        })?;
        self.emit(Statement::Labeled(outer, body));
        Ok(Valued::one(result, option))
    }

    /// The constants 0, 1, and 2 of `u32`.
    fn power_constants(&mut self) -> Lowered<[LocalId; 3]> {
        let ty = Ty::Integer(Integer::U32);
        let mut numbers = [0u64, 1, 2].into_iter().map(|bits| {
            let value = Value::Number(bits);
            self.assign("number", ty.clone(), value)
                .and_then(|value| value.local())
        });
        let zero = numbers.next().ok_or(Problem::Broken("a constant"))??;
        let one = numbers.next().ok_or(Problem::Broken("a constant"))??;
        let two = numbers.next().ok_or(Problem::Broken("a constant"))??;
        Ok([zero, one, two])
    }

    /// One round of exponentiation by squaring.
    fn power_round(&mut self, power: &Power) -> Lowered<()> {
        let more = self.u32_compare(Comparison::Greater, power.exponent, power.zero)?;
        let (then, ()) = self.block(|this| this.power_step(power))?;
        self.emit(Statement::If {
            condition: more,
            then,
            otherwise: Block(vec![Statement::Break(power.label)]),
        });
        Ok(())
    }

    /// Multiplies the result and squares the base, while the exponent still has bits.
    fn power_step(&mut self, power: &Power) -> Lowered<()> {
        let u32 = types::number_type(Number::Integer(Integer::U32));
        let odd = Value::Bits {
            operator: BitOperator::And,
            number: u32,
            left: power.exponent,
            right: power.one,
        };
        let odd = self
            .assign("odd", Ty::Integer(Integer::U32), odd)?
            .local()?;
        let is_odd = self.u32_compare(Comparison::Equal, odd, power.one)?;
        let overflow = power.overflow.clone();
        let (then, ()) = self.block(|this| {
            let product = this.multiplied(power.integer, power.result, power.base, overflow)?;
            this.emit(Statement::Set(power.result, product));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: is_odd,
            then,
            otherwise: Block::default(),
        });
        let half = Value::Arithmetic {
            operator: Operator::Divide,
            number: u32,
            left: power.exponent,
            right: power.two,
            unfit: Unfit::Panics(None),
        };
        let half = self
            .assign("half", Ty::Integer(Integer::U32), half)?
            .local()?;
        self.emit(Statement::Set(power.exponent, half));
        let more = self.u32_compare(Comparison::Greater, power.exponent, power.zero)?;
        let overflow = power.overflow.clone();
        let (then, ()) = self.block(|this| {
            let square = this.multiplied(power.integer, power.base, power.base, overflow)?;
            this.emit(Statement::Set(power.base, square));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: more,
            then,
            otherwise: Block::default(),
        });
        Ok(())
    }

    /// `left operator right` for two `u32` locals.
    fn u32_compare(
        &mut self,
        operator: Comparison,
        left: LocalId,
        right: LocalId,
    ) -> Lowered<LocalId> {
        let number = types::number_type(Number::Integer(Integer::U32));
        let compared = Value::Compare {
            operator,
            compared: Compared::Number(number),
            left,
            right,
        };
        self.assign("compared", Ty::Bool, compared)?.local()
    }

    /// `left * right`, or leaves the block with `None` when it does not fit.
    fn multiplied(
        &mut self,
        integer: Integer,
        left: LocalId,
        right: LocalId,
        overflow: Overflow,
    ) -> Lowered<LocalId> {
        let ty = Ty::Integer(integer);
        let number = types::number_type(Number::Integer(integer));
        let product = self.local_of("product", &ty)?;
        let (unfit, stop) = match overflow {
            Overflow::Panics => (Unfit::Panics(None), None),
            Overflow::Try {
                result,
                outer,
                option,
                none,
            } => (Unfit::Stops, Some((result, outer, option, none))),
        };
        if let Some((result, outer, option, none)) = stop {
            let stopped = self.local("stopped", Class::Number)?;
            let signal = self.local("signal", Class::Number)?;
            let (then, ()) = self.block(|this| {
                let value = this.assign("none", option, Value::Static(none))?;
                this.emit(Statement::Set(result, value.local()?));
                this.emit(Statement::Break(outer));
                Ok(())
            })?;
            let arithmetic = Value::Arithmetic {
                operator: Operator::Multiply,
                number,
                left,
                right,
                unfit,
            };
            self.emit(Statement::Let(product, arithmetic));
            self.emit(Statement::Stopped {
                value: stopped,
                signal,
                then,
            });
            return Ok(product);
        }
        let arithmetic = Value::Arithmetic {
            operator: Operator::Multiply,
            number,
            left,
            right,
            unfit,
        };
        self.emit(Statement::Let(product, arithmetic));
        Ok(product)
    }
}

/// The moving parts of exponentiation by squaring.
struct Power {
    integer: Integer,
    base: LocalId,
    exponent: LocalId,
    result: LocalId,
    label: LabelId,
    zero: LocalId,
    one: LocalId,
    two: LocalId,
    overflow: Overflow,
}

/// What happens when a product does not fit.
#[derive(Clone)]
enum Overflow {
    Panics,
    Try {
        result: LocalId,
        outer: LabelId,
        option: Ty,
        none: StaticId,
    },
}
