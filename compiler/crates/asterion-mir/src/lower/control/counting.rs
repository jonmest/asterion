//! A `for` over a range of whole numbers, as a loop that counts (EXP-19).
//!
//! The range is made once, and the loop reads its two ends and whether it has the upper end
//! (`from`, `to`, `has_end`). The number of the next round is kept in a local, and so is whether
//! there is a next round, which is known before the body runs, so that `continue` works. The loop
//! calls nothing and makes no object. A range that starts after its end, or at its end without
//! the upper end, has no round. A range with the upper end stops at `to` without adding one to
//! it, so one that ends at the largest number of its type does not go around. A range without it
//! adds one only to a number that is less than `to`.

use asterion_abi::NumberType;
use asterion_core::{Integer, Ty};

use crate::lower::code::function::{Lowering, Valued};
use crate::lower::control::loops::ForLoop;
use crate::lower::effects::Exit;
use crate::lower::types;
use crate::problem::Lowered;
use crate::tree::{Block, LocalId, Statement};
use crate::values::{Compared, Comparison, Operator, Value};

/// The locals of a counting loop.
#[derive(Debug, Clone, Copy)]
struct Counter {
    /// The number of the next round.
    number: LocalId,
    /// Whether there is a next round.
    more: LocalId,
    /// The upper end of the range.
    to: LocalId,
    /// Whether the range has the upper end.
    has_end: LocalId,
    /// The type of the numbers.
    integer: Integer,
}

impl Lowering<'_, '_> {
    /// The loop of a `for` over a range of whole numbers.
    pub(super) fn counting_loop(&mut self, found: &ForLoop, integer: Integer) -> Lowered<Valued> {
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
        let number = self.assign("number", ty.clone(), Value::Copy(from))?.local;
        let less = self.compare_numbers(Comparison::Less, integer, from, to)?;
        let within = self.compare_numbers(Comparison::LessOrEqual, integer, from, to)?;
        let more = self.assign("more", Ty::Bool, Value::Copy(less))?.local;
        let first = Block(vec![Statement::Set(more, within)]);
        self.emit(Statement::If {
            condition: has_end,
            then: first,
            otherwise: Block(Vec::new()),
        });
        let counter = Counter {
            number,
            more,
            to,
            has_end,
            integer,
        };
        let label = self.loop_label(found.id);
        self.exits.push(Exit::Loop(label));
        let block = self.block(|this| this.round(found, &counter));
        self.exits.pop();
        let (block, ()) = block?;
        self.emit(Statement::Loop(label, block));
        self.unit()
    }

    /// One round: leaves if there is none, gives the number to the pattern, counts on, and runs the
    /// body.
    fn round(&mut self, found: &ForLoop, counter: &Counter) -> Lowered<()> {
        let label = self.loop_label(found.id);
        self.leave_unless(counter.more, label);
        let ty = Ty::Integer(counter.integer);
        let item = self.assign("item", ty, Value::Copy(counter.number))?;
        self.count_on(counter)?;
        self.bind_pattern(found.item, &item)?;
        self.expression(found.round)?;
        Ok(())
    }

    /// Moves to the next number, or ends the range.
    fn count_on(&mut self, counter: &Counter) -> Lowered<()> {
        let integer = counter.integer;
        let (with_end, ()) = self.block(|this| {
            let at_end =
                this.compare_numbers(Comparison::Equal, integer, counter.number, counter.to)?;
            let (finish, ()) = this.block(|this| this.end_range(counter))?;
            let (add, ()) = this.block(|this| this.add_one(counter))?;
            this.emit(Statement::If {
                condition: at_end,
                then: finish,
                otherwise: add,
            });
            Ok(())
        })?;
        let (without_end, ()) = self.block(|this| {
            this.add_one(counter)?;
            let more =
                this.compare_numbers(Comparison::Less, integer, counter.number, counter.to)?;
            this.emit(Statement::Set(counter.more, more));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: counter.has_end,
            then: with_end,
            otherwise: without_end,
        });
        Ok(())
    }

    /// The range has no more rounds.
    fn end_range(&mut self, counter: &Counter) -> Lowered<()> {
        let none = self.number(Ty::Bool, 0)?;
        self.emit(Statement::Set(counter.more, none.local));
        Ok(())
    }

    /// Adds one to the number of the next round. It is less than the end, so this does not overflow.
    fn add_one(&mut self, counter: &Counter) -> Lowered<()> {
        let one = self.number(Ty::Integer(counter.integer), 1)?;
        let value = Value::Arithmetic {
            operator: Operator::Add,
            number: types::integer_type(counter.integer),
            left: counter.number,
            right: one.local,
            place: None,
        };
        let sum = self.assign("number", Ty::Integer(counter.integer), value)?;
        self.emit(Statement::Set(counter.number, sum.local));
        Ok(())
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
