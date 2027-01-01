//! The remainder of a number without a sign by a power of two is its lowest bits: `n % 8` is `n & 7`.
//! The remainder of a signed number by a power of two is zero exactly when its lowest bits are zero, so a
//! comparison with zero can ask that as well: `n % 2 == 0` is `n & 1 == 0`.
//!
//! A division can panic, so the passes that move or leave out something stop at it. Taking bits cannot, and they go on.
//! `update` of a map asks in this way whether a key is there.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_abi::NumberType;
use asterion_mir::{
    BitOperator, Block, Class, Compared, Comparison, Function, Holds, Local, LocalId, Operator,
    Statement, Unfit, Value, blocks, change,
};

use crate::uses::Uses;

/// Changes a function, and says whether it did.
pub(crate) fn put(function: &mut Function) -> bool {
    if !has_remainder(&function.body) {
        return false;
    }
    let uses = Uses::of(function);
    let mut masks = Masks {
        powers: BTreeMap::new(),
        zeros: BTreeSet::new(),
        signed: BTreeMap::new(),
        zero_tested: BTreeSet::new(),
        locals: &mut function.locals,
        has_changed: false,
    };
    masks.note(&function.body, &uses);
    masks.find_zero_tests(&function.body);
    let body = mem::take(&mut function.body);
    function.body = masks.block(body);
    masks.has_changed
}

fn has_remainder(Block(statements): &Block) -> bool {
    statements.iter().any(|statement| {
        matches!(statement, Statement::Let(_, value) if whole_remainder(value).is_some())
            || blocks::inner_blocks(statement)
                .into_iter()
                .any(has_remainder)
    })
}

/// The type and both numbers of a remainder of whole numbers. After one that `Stops`, a `Stopped` reads its stop
/// signal, so it stays.
fn whole_remainder(value: &Value) -> Option<(NumberType, LocalId, LocalId)> {
    if let Value::Arithmetic {
        operator: Operator::Remainder,
        number,
        left,
        right,
        unfit: Unfit::Panics(_),
    } = value
        && matches!(
            number,
            NumberType::I8
                | NumberType::I16
                | NumberType::I32
                | NumberType::I64
                | NumberType::U8
                | NumberType::U16
                | NumberType::U32
                | NumberType::U64
                | NumberType::Usize
        )
    {
        Some((*number, *left, *right))
    } else {
        None
    }
}

fn is_unsigned(number: NumberType) -> bool {
    matches!(
        number,
        NumberType::U8 | NumberType::U16 | NumberType::U32 | NumberType::U64 | NumberType::Usize
    )
}

/// The type and both numbers of a remainder of numbers without a sign. With a sign, it can be less than 0, which bits
/// are not.
fn remainder(value: &Value) -> Option<(NumberType, LocalId, LocalId)> {
    let (number, left, right) = whole_remainder(value)?;
    is_unsigned(number).then_some((number, left, right))
}

/// The type, the number, and the power of two of a remainder of a signed number. Its value can have the sign of the
/// number, so it is only the bits when the code asks whether it is zero.
fn signed_remainder(value: &Value) -> Option<(NumberType, LocalId, LocalId)> {
    let (number, left, right) = whole_remainder(value)?;
    (!is_unsigned(number)).then_some((number, left, right))
}

struct Masks<'function> {
    /// The locals that are a power of two. Each gets its number once.
    powers: BTreeMap<LocalId, u64>,
    /// The locals that are zero, which a comparison asks for.
    zeros: BTreeSet<LocalId>,
    /// The remainders with a sign, by the local that gets them: its type, number, and power of two.
    signed: BTreeMap<LocalId, (NumberType, LocalId, u64)>,
    /// The signed remainders whose only use is a comparison with zero.
    zero_tested: BTreeSet<LocalId>,
    locals: &'function mut Vec<Local>,
    has_changed: bool,
}

impl Masks<'_> {
    fn note(&mut self, Block(statements): &Block, uses: &Uses) {
        for statement in statements {
            if let Statement::Let(local, value) = statement {
                self.note_value(*local, value, uses);
            }
            for inner in blocks::inner_blocks(statement) {
                self.note(inner, uses);
            }
        }
    }

    fn note_value(&mut self, local: LocalId, value: &Value, uses: &Uses) {
        if let Value::Number(number) = value {
            if uses.is_fixed(local) {
                if number.is_power_of_two() {
                    self.powers.insert(local, *number);
                }
                if *number == 0 {
                    self.zeros.insert(local);
                }
            }
            return;
        }
        if let Some((number, left, right)) = signed_remainder(value)
            && uses.of_local(local).reads == 1
            && let Some(power) = self.powers.get(&right).copied()
        {
            self.signed.insert(local, (number, left, power));
        }
    }

    /// Notes the signed remainders whose only use is an equality or inequality with zero.
    fn find_zero_tests(&mut self, Block(statements): &Block) {
        for statement in statements {
            if let Statement::Let(_, value) = statement {
                self.note_zero_test(value);
            }
            for inner in blocks::inner_blocks(statement) {
                self.find_zero_tests(inner);
            }
        }
    }

    fn note_zero_test(&mut self, value: &Value) {
        let Value::Compare {
            operator: Comparison::Equal | Comparison::NotEqual,
            compared: Compared::Number(number),
            left,
            right,
        } = value
        else {
            return;
        };
        let (left, right, number) = (*left, *right, *number);
        if self.is_zero_test(left, right, number) {
            self.zero_tested.insert(left);
        }
        if self.is_zero_test(right, left, number) {
            self.zero_tested.insert(right);
        }
    }

    fn is_zero_test(&self, local: LocalId, zero: LocalId, number: NumberType) -> bool {
        self.zeros.contains(&zero)
            && self
                .signed
                .get(&local)
                .is_some_and(|(own, _, _)| *own == number)
    }

    fn replacement(&self, local: LocalId, value: &Value) -> Option<(NumberType, LocalId, u64)> {
        if let Some((number, left, right)) = remainder(value) {
            return self.powers.get(&right).map(|power| (number, left, *power));
        }
        if self.zero_tested.contains(&local)
            && let Some(&(number, left, power)) = self.signed.get(&local)
        {
            return Some((number, left, power));
        }
        None
    }

    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::with_capacity(statements.len());
        for mut statement in statements {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if let Statement::Let(local, value) = &mut statement
                && let Some((number, left, power)) = self.replacement(*local, value)
            {
                let mask = LocalId(u32::try_from(self.locals.len()).unwrap_or(u32::MAX));
                self.locals.push(Local {
                    name: "mask".to_owned(),
                    class: Class::Number,
                    site: None,
                    holds: Holds::Value,
                });
                output.push(Statement::Let(mask, Value::Number(power - 1)));
                *value = Value::Bits {
                    operator: BitOperator::And,
                    number,
                    left,
                    right: mask,
                };
                self.has_changed = true;
            }
            output.push(statement);
        }
        Block(output)
    }
}
