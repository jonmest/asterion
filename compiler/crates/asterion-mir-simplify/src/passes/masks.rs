//! The remainder of a number without a sign by a power of two is its lowest bits: `n % 8` is `n & 7`.
//!
//! A division can panic, so the passes that move or leave out something stop at it. Taking bits cannot, and they go on.
//! `update` of a map asks in this way whether a key is there.

use std::collections::BTreeMap;
use std::mem;

use asterion_abi::NumberType;
use asterion_mir::{
    BitOperator, Block, Class, Function, Holds, Local, LocalId, Operator, Statement, Unfit, Value,
    blocks, change,
};

/// Changes a function, and says whether it did.
pub(crate) fn put(function: &mut Function) -> bool {
    if !has_remainder(&function.body) {
        return false;
    }
    let mut masks = Masks {
        powers: BTreeMap::new(),
        locals: &mut function.locals,
        has_changed: false,
    };
    masks.note(&function.body);
    let body = mem::take(&mut function.body);
    function.body = masks.block(body);
    masks.has_changed
}

fn has_remainder(Block(statements): &Block) -> bool {
    statements.iter().any(|statement| {
        matches!(statement, Statement::Let(_, value) if remainder(value).is_some())
            || blocks::inner_blocks(statement)
                .into_iter()
                .any(has_remainder)
    })
}

/// The type and both numbers of a remainder of numbers without a sign. With a sign, it can be less than 0, which bits are
/// not. After one that `Stops`, a `Stopped` reads its stop signal, so it stays.
fn remainder(value: &Value) -> Option<(NumberType, LocalId, LocalId)> {
    if let Value::Arithmetic {
        operator: Operator::Remainder,
        number,
        left,
        right,
        unfit: Unfit::Panics(_),
    } = value
        && matches!(
            number,
            NumberType::U8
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

struct Masks<'function> {
    /// The locals that are a power of two. Each gets its number once.
    powers: BTreeMap<LocalId, u64>,
    locals: &'function mut Vec<Local>,
    has_changed: bool,
}

impl Masks<'_> {
    fn note(&mut self, Block(statements): &Block) {
        for statement in statements {
            if let Statement::Let(local, Value::Number(number)) = statement
                && number.is_power_of_two()
            {
                self.powers.insert(*local, *number);
            }
            for inner in blocks::inner_blocks(statement) {
                self.note(inner);
            }
        }
    }

    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::with_capacity(statements.len());
        for mut statement in statements {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if let Statement::Let(_, value) = &mut statement
                && let Some((number, left, right)) = remainder(value)
                && let Some(power) = self.powers.get(&right).copied()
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
