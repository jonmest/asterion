//! Keeps a comparison until a branch or a word needs it.
//!
//! A local that gets a comparison is a word of 0 or 1 in MIR, and a branch reads that word. Making
//! the word takes an `icmp` and a `uextend`, and a loop that leaves on a false condition needs
//! another comparison against zero. A branch can use the `icmp` itself, and can ask for the
//! comparison that it needs, so a loop that tests for its end has no extra instruction.

use asterion_abi::NumberType;
use asterion_mir::{Compared, Comparison, LocalId, Value as MirValue};
use cranelift_codegen::ir::condcodes::{CondCode, IntCC};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{Block, InstBuilder, Value};

use crate::conversions;
use crate::facts::{self, Family, Truth};
use crate::function::Translator;
use crate::numbers::Operands;
use crate::problem::{Made, Problem};

/// A `Bool` whose word has not been computed yet, or whose comparison result is kept.
#[derive(Debug, Clone)]
pub(super) enum Condition {
    /// A word that is already in a register.
    Word(Value),
    /// What local facts proved before any code ran.
    Known(Truth),
    /// A comparison of two whole words, with its condition code.
    Int {
        /// The condition code of the comparison.
        cc: IntCC,
        /// The left word.
        left: Value,
        /// The right word.
        right: Value,
    },
    /// A comparison of two numbers with a point.
    Float {
        /// What the comparison asks.
        operator: Comparison,
        /// The left number.
        left: Value,
        /// The right number.
        right: Value,
    },
    /// The opposite of another condition.
    Not(Box<Condition>),
}

/// A condition of one local, and the comparison that a branch in one block already made.
#[derive(Clone)]
pub(super) struct Pending {
    /// What the local stands for.
    condition: Condition,
    /// The block, the value of its branch test, and whether that value is the opposite.
    flag: Option<(Block, Value, bool)>,
}

impl Condition {
    /// Whether local facts already know which way it goes.
    fn truth(&self) -> Option<Truth> {
        match self {
            Condition::Known(truth) => Some(*truth),
            Condition::Not(inner) => inner.truth().map(Truth::flip),
            Condition::Word(_) | Condition::Int { .. } | Condition::Float { .. } => None,
        }
    }
}

/// The opposite of a comparison, as in `facts::interval::opposite`.
fn opposite(operator: Comparison) -> Comparison {
    match operator {
        Comparison::Equal => Comparison::NotEqual,
        Comparison::NotEqual => Comparison::Equal,
        Comparison::Less => Comparison::GreaterOrEqual,
        Comparison::LessOrEqual => Comparison::Greater,
        Comparison::Greater => Comparison::LessOrEqual,
        Comparison::GreaterOrEqual => Comparison::Less,
    }
}

impl Translator<'_, '_> {
    /// Leaves a comparison or a `Not` of one out of the code until something reads the local or
    /// branches on it. Gives back whether it did.
    pub(super) fn defer_condition(&mut self, local: LocalId, value: &MirValue) -> Made<bool> {
        let is_condition = matches!(value, MirValue::Compare { .. } | MirValue::Not(_));
        if self.watch.is_some() || !is_condition || !self.is_once(local)? {
            return Ok(false);
        }
        let Some(condition) = self.condition_value(value)? else {
            return Ok(false);
        };
        self.conditions.insert(
            local,
            Pending {
                condition,
                flag: None,
            },
        );
        Ok(true)
    }

    /// The condition that a value makes, if its result can wait.
    fn condition_value(&mut self, value: &MirValue) -> Made<Option<Condition>> {
        match value {
            MirValue::Not(operand) => {
                let inner = match self.conditions.get(operand) {
                    Some(pending) => pending.condition.clone(),
                    None => Condition::Word(self.get(*operand)?),
                };
                Ok(Some(Condition::Not(Box::new(inner))))
            }
            MirValue::Compare {
                operator,
                compared,
                left,
                right,
            } => self.compare_condition(*operator, *compared, *left, *right),
            _ => Ok(None),
        }
    }

    /// A comparison of two values, with both operands read now so that a later change of a local
    /// cannot change it.
    fn compare_condition(
        &mut self,
        operator: Comparison,
        compared: Compared,
        left: LocalId,
        right: LocalId,
    ) -> Made<Option<Condition>> {
        if let Some(truth) = self.current_safety().known() {
            return Ok(Some(Condition::Known(truth)));
        }
        match compared {
            Compared::Text => Ok(None),
            Compared::Word => {
                let (left, right) = (self.get(left)?, self.get(right)?);
                Ok(Some(Condition::Int {
                    cc: conversions::unsigned_comparison(operator),
                    left,
                    right,
                }))
            }
            Compared::Number(number) => self.number_condition(operator, number, left, right),
        }
    }

    /// A comparison of two numbers of one type.
    fn number_condition(
        &mut self,
        operator: Comparison,
        number: NumberType,
        left: LocalId,
        right: LocalId,
    ) -> Made<Option<Condition>> {
        let family = facts::family(number);
        let condition = match family {
            Family::F32 | Family::F64 => {
                let left = self.get_float(left, number)?;
                let right = self.get_float(right, number)?;
                Condition::Float {
                    operator,
                    left,
                    right,
                }
            }
            Family::Signed(..) | Family::Unsigned(_) => {
                let cc = match family {
                    Family::Signed(..) => conversions::signed_comparison(operator),
                    Family::Unsigned(_) | Family::F32 | Family::F64 => {
                        conversions::unsigned_comparison(operator)
                    }
                };
                let (left, right) = (self.get(left)?, self.get(right)?);
                Condition::Int { cc, left, right }
            }
        };
        Ok(Some(condition))
    }

    /// The condition that a local has now, or its word as a condition.
    pub(super) fn condition_of(&mut self, local: LocalId) -> Made<Condition> {
        if let Some(pending) = self.conditions.get(&local) {
            return Ok(pending.condition.clone());
        }
        Ok(Condition::Word(self.get(local)?))
    }

    /// Whether local facts know the condition of a local.
    pub(super) fn known_condition(&self, local: LocalId) -> Option<Truth> {
        self.conditions.get(&local)?.condition.truth()
    }

    /// The value that a branch tests for `condition`, where `invert` asks for the opposite way.
    /// Reuses the comparison of the same block if there is one.
    pub(super) fn condition_flag(
        &mut self,
        local: LocalId,
        condition: &Condition,
        invert: bool,
    ) -> Made<Value> {
        let block = self.builder.current_block();
        let cached = self
            .conditions
            .get(&local)
            .and_then(|pending| pending.flag)
            .filter(|(made, _, was_invert)| Some(*made) == block && *was_invert == invert);
        if let Some((_, value, _)) = cached {
            return Ok(value);
        }
        let value = self.flag_of(condition, invert)?;
        if let Some(block) = block
            && let Some(pending) = self.conditions.get_mut(&local)
        {
            pending.flag = Some((block, value, invert));
        }
        Ok(value)
    }

    /// A branch test for a condition, as an `I8` comparison or a word.
    fn flag_of(&mut self, condition: &Condition, invert: bool) -> Made<Value> {
        match condition {
            Condition::Known(truth) => {
                let holds = matches!(truth, Truth::Holds) ^ invert;
                Ok(self.builder.ins().iconst(I64, i64::from(holds)))
            }
            Condition::Word(word) => {
                if invert {
                    Ok(self.builder.ins().icmp_imm(IntCC::Equal, *word, 0))
                } else {
                    Ok(*word)
                }
            }
            Condition::Int { cc, left, right } => {
                let cc = if invert { cc.complement() } else { *cc };
                Ok(self.builder.ins().icmp(cc, *left, *right))
            }
            Condition::Float {
                operator,
                left,
                right,
            } => {
                let operator = if invert {
                    opposite(*operator)
                } else {
                    *operator
                };
                let operands = Operands {
                    left: *left,
                    right: *right,
                };
                Ok(self.compare_floats_flag(operator, operands))
            }
            Condition::Not(inner) => self.flag_of(inner, !invert),
        }
    }

    /// The word of a condition, 0 or 1.
    fn condition_word(&mut self, condition: &Condition) -> Made<Value> {
        let flag = self.flag_of(condition, false)?;
        let ty = self.builder.func.dfg.value_type(flag);
        if ty == I64 {
            return Ok(flag);
        }
        Ok(self.builder.ins().uextend(I64, flag))
    }

    /// Makes the word of a condition local where something reads it. A condition can be read
    /// in more than one branch, so its word stays here and is made again in each block; a local
    /// that holds one must not keep a value from one branch for another.
    pub(super) fn materialize_condition(&mut self, local: LocalId) -> Made<Value> {
        let pending = self.conditions.get(&local).cloned();
        let pending = pending.ok_or(Problem::Broken("a condition that is not there"))?;
        let block = self.builder.current_block();
        let cached = pending.flag.filter(|(made, _, _)| Some(*made) == block);
        let word = match cached {
            Some((_, flag, inverted)) => {
                let ty = self.builder.func.dfg.value_type(flag);
                let word = if ty == I64 {
                    flag
                } else {
                    self.builder.ins().uextend(I64, flag)
                };
                if inverted {
                    self.builder.ins().bxor_imm(word, 1)
                } else {
                    word
                }
            }
            None => self.condition_word(&pending.condition)?,
        };
        if !self.is_once(local)? {
            self.set(local, word)?;
        }
        Ok(word)
    }
}
