//! A `for` over an array or a list, as a loop that walks through it without the calls of `Iter`
//! (EXP-19). Each round of the general loop asks `next`, which makes an `Option` and a pair for
//! the element and the state. This loop keeps the position, or the rest of the list, in a local,
//! and reads the element from the array or from the first link.
//!
//! As in the general loop, the position or the rest is moved on before the body runs, so that
//! `continue` works. The array or list is held by the loop, so that what the body does with the
//! variable that it came from does not change it.

use asterion_abi::NumberType;
use asterion_core::{Integer, Ty};

use crate::code::function::{Lowering, Valued};
use crate::control::loops::ForLoop;
use crate::effects::Exit;
use crate::problem::{Lowered, Problem};
use crate::types;
use asterion_mir::Statement;
use asterion_mir::{Compared, Comparison, Operator, Value};

impl Lowering<'_, '_> {
    /// The loop of a `for` over an array.
    pub(super) fn array_loop(&mut self, found: &ForLoop) -> Lowered<Valued> {
        if let Some(fused) = self.fused_array_loop(found)? {
            return Ok(fused);
        }
        let items = self.expression(found.items)?;
        let element = self.element_of(&items.ty)?;
        let usize = Ty::Integer(Integer::Usize);
        let length = self.assign("length", usize.clone(), Value::Length(items.local))?;
        let zero = self.number(usize.clone(), 0)?;
        let position = self.assign("position", usize.clone(), Value::Copy(zero.local))?;
        let label = self.loop_label(found.id);
        self.exits.push(Exit::Loop(label));
        let block = self.block(|this| {
            let inside = Value::Compare {
                operator: Comparison::Less,
                compared: Compared::Number(NumberType::Usize),
                left: position.local,
                right: length.local,
            };
            let inside = this.assign("inside", Ty::Bool, inside)?;
            this.leave_unless(inside.local, label);
            let read = Value::Element(items.local, position.local);
            let item = this.assign("element", element, read)?;
            let one = this.number(usize.clone(), 1)?;
            // The position is less than the length, so one more does not overflow.
            let value = Value::Wrapping {
                operator: Operator::Add,
                number: types::integer_type(Integer::Usize),
                left: position.local,
                right: one.local,
            };
            let next = this.assign("position", usize, value)?;
            this.emit(Statement::Set(position.local, next.local));
            this.round_with(found, &item)
        });
        self.exits.pop();
        let (block, ()) = block?;
        self.emit(Statement::Loop(label, block));
        self.unit()
    }

    /// The type of the elements of an array, which can be inside of `opaque` types that pass on its
    /// `Iter` (MOD-17).
    fn element_of(&self, items: &Ty) -> Lowered<Ty> {
        if let Ty::Array(element) = items {
            return Ok((**element).clone());
        }
        let inside = self.unwrapped(items)?;
        if inside == *items {
            return Err(Problem::Broken("a loop over an array that is not one"));
        }
        self.element_of(&inside)
    }

    /// The loop of a `for` over a list.
    pub(super) fn list_loop(&mut self, found: &ForLoop) -> Lowered<Valued> {
        let items = self.expression(found.items)?;
        let layout = self.context.fields_of(&items.ty, Some("Link"))?;
        let (link, first, rest) = (layout.tag, layout.field("_0")?, layout.field("_1")?);
        let remaining = self.assign("rest", items.ty.clone(), Value::Copy(items.local))?;
        let label = self.loop_label(found.id);
        self.exits.push(Exit::Loop(label));
        let block = self.block(|this| {
            let tag = Ty::Integer(Integer::U16);
            let tag = this.assign("tag", tag, Value::Tag(remaining.local))?;
            let expected = this.number(Ty::Integer(Integer::U16), u64::from(link))?;
            let is_link = Value::Compare {
                operator: Comparison::Equal,
                compared: Compared::Word,
                left: tag.local,
                right: expected.local,
            };
            let is_link = this.assign("is_link", Ty::Bool, is_link)?;
            this.leave_unless(is_link.local, label);
            let item = this.assign("item", first.1, Value::Field(remaining.local, first.0))?;
            let after = this.assign(
                "rest",
                items.ty.clone(),
                Value::Field(remaining.local, rest.0),
            )?;
            this.emit(Statement::Set(remaining.local, after.local));
            this.round_with(found, &item)
        });
        self.exits.pop();
        let (block, ()) = block?;
        self.emit(Statement::Loop(label, block));
        self.unit()
    }

    /// Gives the element to the pattern of the loop, and runs the body.
    fn round_with(&mut self, found: &ForLoop, item: &Valued) -> Lowered<()> {
        self.bind_pattern(found.item, item)?;
        self.expression(found.round)?;
        Ok(())
    }
}
