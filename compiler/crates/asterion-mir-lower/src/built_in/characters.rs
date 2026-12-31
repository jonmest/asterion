//! Lowers the built-in functions of one character, which need no call of the runtime library in their usual case.

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_core::Ty;
use asterion_mir::{BitOperator, Block, Compared, Comparison, LocalId, Operator, Statement, Value};

use crate::code::function::{Lowering, Valued};
use crate::problem::Lowered;

/// The first number that stands for half of a character of UTF-16, and how many there are. None is a character.
const HALVES: u64 = 0xd800;
const HALF_COUNT: u64 = 0x800;

/// The number after the last character.
const AFTER_LAST: u64 = 0x11_0000;

/// The number after the last character of ASCII.
const AFTER_ASCII: u64 = 0x80;

/// The bit in which a small letter of ASCII and its capital letter differ.
const SMALL: u64 = 0x20;

impl Lowering<'_, '_> {
    /// `char_from_code(code)`: the character with this number, if there is one (TYP-41).
    pub(super) fn char_from_code(&mut self, code: LocalId) -> Lowered<Valued> {
        // Only a half of a character gives less than `HALF_COUNT` here. Taking that away sends them to the end of all
        // numbers, behind those that are too large, so one comparison is enough.
        let others = self.bits_with(BitOperator::Xor, code, HALVES)?;
        let moved = self.minus(others, HALF_COUNT)?;
        let is_character = self.is_below(moved, AFTER_LAST - HALF_COUNT)?;
        let ty = self.option_type(Ty::Char)?;
        let some = self.context.fields_of(&ty, Some("Some"))?.tag;
        let none = self.context.fields_of(&ty, Some("None"))?.tag;
        let none = self.context.empty_variant(none)?;
        let found = Value::New {
            tag: some,
            fields: vec![code],
        };
        self.either(is_character, &ty, found, Value::Static(none))
    }

    /// `char_is_letter(character)`: the letters of ASCII are asked for here, and the table of Unicode is in the runtime
    /// library.
    pub(super) fn is_letter(&mut self, character: LocalId) -> Lowered<Valued> {
        let small = self.bits_with(BitOperator::Or, character, SMALL)?;
        let from_a = self.minus(small, u64::from(b'a'))?;
        let is_ascii_letter = self.is_below(from_a, 26)?;
        let is_ascii = self.is_below(character, AFTER_ASCII)?;
        let other = Value::Runtime(RuntimeFunction::CharIsLetter, vec![character]);
        self.either(is_ascii, &Ty::Bool, Value::Copy(is_ascii_letter), other)
    }

    fn bits_with(&mut self, operator: BitOperator, left: LocalId, number: u64) -> Lowered<LocalId> {
        let right = self.number(Ty::Unit, number)?.local;
        let bits = Value::Bits {
            operator,
            number: NumberType::U32,
            left,
            right,
        };
        Ok(self.assign("bits", Ty::Unit, bits)?.local)
    }

    /// A `u32` less a number, which goes around below zero.
    fn minus(&mut self, left: LocalId, number: u64) -> Lowered<LocalId> {
        let right = self.number(Ty::Unit, number)?.local;
        let less = Value::Wrapping {
            operator: Operator::Subtract,
            number: NumberType::U32,
            left,
            right,
        };
        Ok(self.assign("less", Ty::Unit, less)?.local)
    }

    fn is_below(&mut self, left: LocalId, end: u64) -> Lowered<LocalId> {
        let right = self.number(Ty::Unit, end)?.local;
        let below = Value::Compare {
            operator: Comparison::Less,
            compared: Compared::Number(NumberType::U32),
            left,
            right,
        };
        Ok(self.assign("below", Ty::Bool, below)?.local)
    }

    /// One of two values, of which only one is computed.
    fn either(
        &mut self,
        condition: LocalId,
        ty: &Ty,
        then: Value,
        otherwise: Value,
    ) -> Lowered<Valued> {
        let result = self.local_of("either", ty)?;
        self.emit(Statement::Declare(result));
        let mut way = |value: Value| -> Lowered<Block> {
            let (block, ()) = self.block(|this| {
                let value = this.assign("way", ty.clone(), value)?;
                this.emit(Statement::Set(result, value.local));
                Ok(())
            })?;
            Ok(block)
        };
        let (then, otherwise) = (way(then)?, way(otherwise)?);
        self.emit(Statement::If {
            condition,
            then,
            otherwise,
        });
        Ok(Valued {
            local: result,
            ty: ty.clone(),
        })
    }
}
