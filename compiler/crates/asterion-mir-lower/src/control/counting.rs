//! A `for` over a range of whole numbers, as a loop that counts (EXP-19).
//!
//! The range is made once, and the loop reads its two ends and whether it has the upper end
//! (`from`, `to`, `has_end`). Before the loop, the number of rounds that are left is found:
//! `remaining`, the distance from `from` to the last number, which is `to` with the upper end and
//! the number before it without. A round starts when `index`, the number of rounds that started,
//! is not more than `remaining`, and then gives `from + index` to the pattern and adds one to
//! `index`. A range that starts after its end, or at its end without the upper end, has no round:
//! its `index` starts past `remaining`.
//!
//! Both numbers go around when they have to, without a check, and a round costs one compare and
//! two adds, less than the same loop written with `while`, whose adds check for overflow.
//! `index` is a whole number of 64 bits without a sign and `from + index` is never past the last
//! number, so nothing can go around in a range that ends at the largest number of its type. Only
//! a range of all the numbers of a type of 64 bits has more rounds than `index` can count, and
//! no program lives to run them. The loop calls nothing and makes no object.

use asterion_abi::NumberType;
use asterion_core::{Expr, ExprId, Integer, Ty};

use crate::code::function::{Lowering, Valued};
use crate::control::loops::{ForLoop, RangeEnd};
use crate::effects::Exit;
use crate::problem::Lowered;
use crate::types;
use asterion_mir::{Block, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Operator, Value};

/// The locals of a range without its upper end, which counts from one number to the other.
#[derive(Debug, Clone, Copy)]
struct Counting {
    /// The number of this round, which goes up by one after each.
    item: LocalId,
    /// The upper end, which is not counted.
    to: LocalId,
    /// The type of the numbers.
    integer: Integer,
}

/// The locals of a counting loop.
#[derive(Debug, Clone, Copy)]
struct Counter {
    /// The first number.
    from: LocalId,
    /// How many rounds started, as a whole number of 64 bits without a sign.
    index: LocalId,
    /// The distance from the first number to the last one, in the same type as `index`.
    remaining: LocalId,
    /// The type of the numbers.
    integer: Integer,
}

impl Lowering<'_, '_> {
    /// The loop of a `for` over a range of whole numbers.
    pub(super) fn counting_loop(&mut self, found: &ForLoop, integer: Integer) -> Lowered<Valued> {
        if let Some((from, to)) = self.excluded_range(found.items) {
            return self.direct_counting_loop(found, integer, from, to);
        }
        let ty = Ty::Integer(integer);
        let items = self.expression(found.items)?;
        let layout = self.context.fields_of(&items.ty, None)?;
        let read = |this: &mut Self, name: &str, ty: Ty| -> Lowered<LocalId> {
            let (position, _) = layout.field(name)?;
            Ok(this
                .assign(name, ty, Value::Field(items.local, position))?
                .local)
        };
        let from = read(self, "from", ty.clone())?;
        let to = read(self, "to", ty.clone())?;
        let has_end = read(self, "has_end", Ty::Bool)?;
        let counter = self.counter(integer, from, to, has_end)?;
        let label = self.loop_label(found.id);
        self.exits.push(Exit::Loop(label));
        let block = self.block(|this| this.round(found, &counter));
        self.exits.pop();
        let (block, ()) = block?;
        self.emit(Statement::Loop(label, block));
        self.unit()
    }

    /// `a..b`, as the two expressions of its ends, when its items are a call of the prelude's
    /// `range`.
    fn excluded_range(&self, items: ExprId) -> Option<(ExprId, ExprId)> {
        let Expr::Call {
            used, arguments, ..
        } = &self.body.expressions[items]
        else {
            return None;
        };
        if used.member.is_some()
            || self.context.iterations.range_end(used.function) != Some(RangeEnd::Excluded)
        {
            return None;
        }
        let [from, to] = &arguments[..] else {
            return None;
        };
        Some((*from, *to))
    }

    /// A range without its upper end, as a loop with the number as its own counter. The two ends
    /// are copied before the loop, so changing their variables in the body changes nothing.
    fn direct_counting_loop(
        &mut self,
        found: &ForLoop,
        integer: Integer,
        from: ExprId,
        to: ExprId,
    ) -> Lowered<Valued> {
        let ty = Ty::Integer(integer);
        let from = self.expression(from)?;
        let from = self.assign("from", ty.clone(), Value::Copy(from.local))?;
        let to = self.expression(to)?;
        let to = self.assign("to", ty.clone(), Value::Copy(to.local))?;
        let item = self.assign("item", ty, Value::Copy(from.local))?;
        let counting = Counting {
            item: item.local,
            to: to.local,
            integer,
        };
        let label = self.loop_label(found.id);
        self.exits.push(Exit::Loop(label));
        let block = self.block(|this| this.counting_round(found, &counting));
        self.exits.pop();
        let (block, ()) = block?;
        self.emit(Statement::Loop(label, block));
        self.unit()
    }

    /// One round of a range without its upper end: leaves at the end, gives the number to the
    /// pattern, counts on without a check, and runs the body.
    fn counting_round(&mut self, found: &ForLoop, counting: &Counting) -> Lowered<()> {
        let label = self.loop_label(found.id);
        let ty = Ty::Integer(counting.integer);
        let inside = self.compare_numbers(
            Comparison::Less,
            counting.integer,
            counting.item,
            counting.to,
        )?;
        self.leave_unless(inside, label);
        let item = self.assign("number", ty.clone(), Value::Copy(counting.item))?;
        let one = self.number(ty, 1)?;
        let next = self.wrapping_one(Operator::Add, counting.integer, counting.item, one.local)?;
        self.emit(Statement::Set(counting.item, next));
        self.bind_pattern(found.item, &item)?;
        self.expression(found.round)?;
        Ok(())
    }

    /// The locals before the loop: `index` is 0 and `remaining` is the distance to the last
    /// number if there is a round, and `index` is 1 and `remaining` 0 if there is none.
    fn counter(
        &mut self,
        integer: Integer,
        from: LocalId,
        to: LocalId,
        has_end: LocalId,
    ) -> Lowered<Counter> {
        let count = Ty::Integer(Integer::U64);
        let less = self.compare_numbers(Comparison::Less, integer, from, to)?;
        let within = self.compare_numbers(Comparison::LessOrEqual, integer, from, to)?;
        let one = self.number(count.clone(), 1)?.local;
        let zero = self.number(count.clone(), 0)?.local;
        let index = self.assign("index", count.clone(), Value::Copy(one))?.local;
        let remaining = self.assign("remaining", count, Value::Copy(zero))?.local;
        let more = self.assign("more", Ty::Bool, Value::Copy(less))?.local;
        let (with_end, ()) = self.block(|this| {
            this.emit(Statement::Set(more, within));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: has_end,
            then: with_end,
            otherwise: Block::default(),
        });
        let (some, ()) = self.block(|this| {
            let distance = this.distance(to, from)?;
            let (finished, ()) = this.block(|this| {
                let before = this.wrapping_one(Operator::Subtract, Integer::U64, distance, one)?;
                this.emit(Statement::Set(distance, before));
                Ok(())
            })?;
            this.emit(Statement::If {
                condition: has_end,
                then: Block::default(),
                otherwise: finished,
            });
            this.emit(Statement::Set(remaining, distance));
            this.emit(Statement::Set(index, zero));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: more,
            then: some,
            otherwise: Block::default(),
        });
        Ok(Counter {
            from,
            index,
            remaining,
            integer,
        })
    }

    /// One round: leaves if there is none, gives the number to the pattern, counts on, and runs the
    /// body.
    fn round(&mut self, found: &ForLoop, counter: &Counter) -> Lowered<()> {
        let label = self.loop_label(found.id);
        let within = self.compare_numbers(
            Comparison::LessOrEqual,
            Integer::U64,
            counter.index,
            counter.remaining,
        )?;
        self.leave_unless(within, label);
        let number =
            self.wrapping_one(Operator::Add, counter.integer, counter.from, counter.index)?;
        let item = self.assign("item", Ty::Integer(counter.integer), Value::Copy(number))?;
        let one = self.number(Ty::Integer(Integer::U64), 1)?;
        let next = self.wrapping_one(Operator::Add, Integer::U64, counter.index, one.local)?;
        self.emit(Statement::Set(counter.index, next));
        self.bind_pattern(found.item, &item)?;
        self.expression(found.round)?;
        Ok(())
    }

    /// `to - from` as whole numbers of 64 bits without a sign, which is right for the numbers of
    /// every type, as they are kept in 64 bits.
    fn distance(&mut self, to: LocalId, from: LocalId) -> Lowered<LocalId> {
        self.wrapping_one(Operator::Subtract, Integer::U64, to, from)
    }

    /// `left + right` or `left - right` that goes around at the ends of the type.
    fn wrapping_one(
        &mut self,
        operator: Operator,
        integer: Integer,
        left: LocalId,
        right: LocalId,
    ) -> Lowered<LocalId> {
        let value = Value::Wrapping {
            operator,
            number: types::integer_type(integer),
            left,
            right,
        };
        Ok(self.assign("number", Ty::Integer(integer), value)?.local)
    }

    /// `left < right` and the like, for numbers.
    fn compare_numbers(
        &mut self,
        operator: Comparison,
        integer: Integer,
        left: LocalId,
        right: LocalId,
    ) -> Lowered<LocalId> {
        let number: NumberType = types::integer_type(integer);
        let value = Value::Compare {
            operator,
            compared: Compared::Number(number),
            left,
            right,
        };
        Ok(self.assign("compared", Ty::Bool, value)?.local)
    }
}
