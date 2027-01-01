//! A `for` over a range of whole numbers, as a loop that counts (EXP-19).
//!
//! A range written with two ends is lowered directly. Both ends are evaluated once and copied.
//! Without the upper end, a round tests `item < to` before it takes the number, gives the number
//! to the pattern, adds one without a check, and runs the body. With the upper end, the body runs
//! first and the round tests `item == to` before it adds one, so the largest number of the type
//! never goes around. A `continue` leaves the body through a labeled block whose end is where
//! that test and add happen.
//!
//! Another range, such as one held in a variable or `(a..b).reverse()`, is read once as `first`,
//! `last`, `step`, and `is_empty`. `left` is the distance from the number of a round to the last
//! one. A round takes the number, and then moves the number and `left` on by the step. After the
//! last round, the number can go around, but nothing reads it. The direct loop calls nothing and
//! makes no object.

use asterion_abi::NumberType;
use asterion_core::{Expr, ExprId, ForLoop, Integer, Ty};

use crate::code::function::{Lowering, Valued};
use crate::control::loops::RangeEnd;
use crate::effects::Exit;
use crate::problem::Lowered;
use crate::types;
use asterion_mir::{Block, LabelId, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Operator, Value};

/// The locals of a direct counting loop.
#[derive(Debug, Clone, Copy)]
struct Counting {
    /// The number of this round, which goes up by one after each.
    item: LocalId,
    /// The upper end.
    to: LocalId,
    /// The type of the numbers.
    integer: Integer,
}

/// The locals of a loop over a range that is read from its record.
#[derive(Debug, Clone, Copy)]
struct Counter {
    /// The number of this round.
    number: LocalId,
    /// Whether there is a round.
    more: LocalId,
    /// The distance from `number` to the last number, as a whole number of 64 bits without a sign.
    left: LocalId,
    /// The distance between two numbers, in the same type as `left`.
    step: LocalId,
    /// `step`, or what goes around to `-step` if the numbers go down.
    change: LocalId,
    /// 0 in the same type as `left`.
    zero: LocalId,
    /// The type of the numbers.
    integer: Integer,
}

impl Lowering<'_, '_> {
    /// The loop of a `for` over a range of whole numbers.
    pub(super) fn counting_loop(&mut self, found: &ForLoop, integer: Integer) -> Lowered<Valued> {
        if let Some((from, to, end)) = self.range_ends(found.kept.value) {
            return match end {
                RangeEnd::Excluded => self.direct_counting_loop(found, integer, from, to),
                RangeEnd::Included => self.inclusive_counting_loop(found, integer, from, to),
            };
        }
        let ty = Ty::Integer(integer);
        let items = self.expression(found.kept.value)?;
        let layout = self.context.fields_of(&items.ty, None)?;
        let read = |this: &mut Self, name: &str, ty: Ty| -> Lowered<LocalId> {
            let (position, _) = layout.field(name)?;
            this.assign(name, ty, Value::Field(items.local()?, position))?
                .local()
        };
        let first = read(self, "first", ty.clone())?;
        let last = read(self, "last", ty)?;
        let step = read(self, "step", Ty::Integer(Integer::U64))?;
        let is_empty = read(self, "is_empty", Ty::Bool)?;
        let counter = self.counter(integer, [first, last], step, is_empty)?;
        let label = self.loop_label(found.id);
        self.exits.push(Exit::Loop(label));
        let block = self.block(|this| this.round(found, &counter));
        self.exits.pop();
        let (block, ()) = block?;
        self.emit(Statement::Loop(label, block));
        self.unit()
    }

    /// `a..b` or `a..=b`, as the two expressions of its ends, when its items are a call of the
    /// prelude's `range` or `range_with_end`.
    fn range_ends(&self, items: ExprId) -> Option<(ExprId, ExprId, RangeEnd)> {
        let Expr::Call {
            used, arguments, ..
        } = &self.body.expressions[items]
        else {
            return None;
        };
        if used.member.is_some() {
            return None;
        }
        let known = &self.context.core.known;
        let end = if Some(used.function) == known.range_without_end {
            RangeEnd::Excluded
        } else if Some(used.function) == known.range_with_end {
            RangeEnd::Included
        } else {
            return None;
        };
        let [from, to] = &arguments[..] else {
            return None;
        };
        Some((*from, *to, end))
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
        let from = self.assign("from", ty.clone(), Value::Copy(from.local()?))?;
        let to = self.expression(to)?;
        let to = self.assign("to", ty.clone(), Value::Copy(to.local()?))?;
        let item = self.assign("item", ty, Value::Copy(from.local()?))?;
        let counting = Counting {
            item: item.local()?,
            to: to.local()?,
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
        let next =
            self.wrapping_one(Operator::Add, counting.integer, counting.item, one.local()?)?;
        self.emit(Statement::Set(counting.item, next));
        self.bind_pattern(found.item, &item)?;
        self.expression(found.round)?;
        Ok(())
    }

    /// A range with its upper end, as a loop that gives each number to the pattern, tests whether
    /// it was the last, and only then counts on, so the largest number does not go around.
    fn inclusive_counting_loop(
        &mut self,
        found: &ForLoop,
        integer: Integer,
        from: ExprId,
        to: ExprId,
    ) -> Lowered<Valued> {
        let ty = Ty::Integer(integer);
        let from = self.expression(from)?;
        let from = self.assign("from", ty.clone(), Value::Copy(from.local()?))?;
        let to = self.expression(to)?;
        let to = self.assign("to", ty.clone(), Value::Copy(to.local()?))?;
        let item = self.assign("item", ty, Value::Copy(from.local()?))?;
        let counting = Counting {
            item: item.local()?,
            to: to.local()?,
            integer,
        };
        let inside =
            self.compare_numbers(Comparison::LessOrEqual, integer, from.local()?, to.local()?)?;
        let label = self.loop_label(found.id);
        self.exits.push(Exit::Loop(label));
        let block = self.block(|this| this.inclusive_rounds(found, &counting));
        self.exits.pop();
        let (then, ()) = block?;
        self.emit(Statement::If {
            condition: inside,
            then,
            otherwise: Block::default(),
        });
        self.unit()
    }

    /// The loop of a range with its upper end: its body, then a break after the last number, and
    /// only then the count on.
    fn inclusive_rounds(&mut self, found: &ForLoop, counting: &Counting) -> Lowered<()> {
        let label = self.loop_label(found.id);
        let cont = self.label();
        self.push_continue_block(found.id, cont);
        let block = self.block(|this| this.inclusive_round(found, counting, cont));
        self.pop_continue_block();
        let (block, ()) = block?;
        self.emit(Statement::Loop(label, block));
        Ok(())
    }

    /// One round of a range with its upper end: the number and its body in a block that a
    /// `continue` leaves, then a break at the last number or a step to the next one.
    fn inclusive_round(
        &mut self,
        found: &ForLoop,
        counting: &Counting,
        cont: LabelId,
    ) -> Lowered<()> {
        let ty = Ty::Integer(counting.integer);
        let number = self.assign("number", ty.clone(), Value::Copy(counting.item))?;
        self.bind_pattern(found.item, &number)?;
        let round = self.block(|this| this.expression(found.round).map(|_| ()));
        let (round, ()) = round?;
        self.emit(Statement::Labeled(cont, round));
        let label = self.loop_label(found.id);
        let last = self.compare_numbers(
            Comparison::Equal,
            counting.integer,
            counting.item,
            counting.to,
        )?;
        self.emit(Statement::If {
            condition: last,
            then: Block(vec![Statement::Break(label)]),
            otherwise: Block::default(),
        });
        let one = self.number(ty, 1)?;
        let next =
            self.wrapping_one(Operator::Add, counting.integer, counting.item, one.local()?)?;
        self.emit(Statement::Set(counting.item, next));
        Ok(())
    }

    /// The locals before the loop, for a range from the first of `ends` to the last.
    fn counter(
        &mut self,
        integer: Integer,
        ends: [LocalId; 2],
        step: LocalId,
        is_empty: LocalId,
    ) -> Lowered<Counter> {
        let count = Ty::Integer(Integer::U64);
        let [first, last] = ends;
        let zero = self.number(count.clone(), 0)?.local()?;
        let number = self.assign("item", Ty::Integer(integer), Value::Copy(first))?;
        let distance = self.distance(last, first)?;
        let left = self.assign("left", count.clone(), Value::Copy(distance))?;
        let change = self.assign("change", count, Value::Copy(step))?;
        let goes_down = self.compare_numbers(Comparison::Less, integer, last, first)?;
        let (then, ()) = self.block(|this| {
            let distance = this.distance(first, last)?;
            this.emit(Statement::Set(left.local()?, distance));
            let back = this.distance(zero, step)?;
            this.emit(Statement::Set(change.local()?, back));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: goes_down,
            then,
            otherwise: Block::default(),
        });
        let more = self.assign("more", Ty::Bool, Value::Not(is_empty))?;
        Ok(Counter {
            number: number.local()?,
            more: more.local()?,
            left: left.local()?,
            step,
            change: change.local()?,
            zero,
            integer,
        })
    }

    /// One round: leaves if there is none, gives the number to the pattern, moves on, and runs the
    /// body.
    fn round(&mut self, found: &ForLoop, counter: &Counter) -> Lowered<()> {
        let label = self.loop_label(found.id);
        self.leave_unless(counter.more, label);
        let ty = Ty::Integer(counter.integer);
        let item = self.assign("number", ty, Value::Copy(counter.number))?;
        let more =
            self.compare_numbers(Comparison::Less, Integer::U64, counter.zero, counter.left)?;
        self.emit(Statement::Set(counter.more, more));
        let left = self.distance(counter.left, counter.step)?;
        self.emit(Statement::Set(counter.left, left));
        let (number, change) = (counter.number, counter.change);
        let next = self.wrapping_one(Operator::Add, counter.integer, number, change)?;
        self.emit(Statement::Set(number, next));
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
        self.assign("number", Ty::Integer(integer), value)?.local()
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
        self.assign("compared", Ty::Bool, value)?.local()
    }
}
