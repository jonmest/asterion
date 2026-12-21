//! Walks the structured blocks of one function and records what each `Let` may leave out.

use std::collections::BTreeSet;
use std::mem;

use asterion_abi::NumberType;
use asterion_mir::blocks;
use asterion_mir::{Block, Compared, Function, LabelId, LocalId, Operator, Statement, Value};

use super::interval::{fits, negate_interval, result_interval, signed_min, whole};
use super::key::{Facts, Safety, SafetyEntry, Truth, TruthSource};

/// Finds the facts of one function.
pub(crate) fn analyze(function: &Function) -> Safety {
    let mut analysis = Analysis {
        facts: Facts::new(function.locals.len()),
        safety: Safety::default(),
        labels: Vec::new(),
    };
    analysis.block(&function.body);
    analysis.safety
}

/// Whether a block can reach the statement after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flow {
    Continues,
    Stops,
}

/// The facts while walking one function; the safety entries are collected for every `Let`.
struct Analysis {
    facts: Facts,
    safety: Safety,
    /// The labels around the current statement; `Some` collects the facts at each break of a
    /// labeled block, and `None` is a loop.
    labels: Vec<(LabelId, Option<Vec<Facts>>)>,
}

impl Analysis {
    fn block(&mut self, Block(statements): &Block) -> Flow {
        for statement in statements {
            if self.statement(statement) == Flow::Stops {
                return Flow::Stops;
            }
        }
        Flow::Continues
    }

    fn statement(&mut self, statement: &Statement) -> Flow {
        match statement {
            Statement::Let(local, value) => self.let_value(*local, value),
            Statement::Declare(local) => {
                self.safety.clear(*local);
                let key = self.facts.fresh_key();
                self.facts.set_local(*local, key);
            }
            Statement::Set(local, from) => {
                self.safety.clear(*local);
                let key = match self.facts.key_of(*from) {
                    Some(key) => key,
                    None => self.facts.fresh_key(),
                };
                self.facts.set_local(*local, key);
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => return self.split(*condition, then, otherwise),
            Statement::Switch { value: _, cases } => return self.switch(cases),
            Statement::Loop(label, body) => self.loop_body(*label, body),
            Statement::Labeled(label, body) => self.labeled_body(*label, body),
            Statement::Stopped {
                value,
                signal,
                then,
            } => self.stopped(*value, *signal, then),
            Statement::Break(label) => {
                self.break_facts(*label);
                return Flow::Stops;
            }
            Statement::Continue(_)
            | Statement::Return(_)
            | Statement::TailCall(..)
            | Statement::Unwind { .. }
            | Statement::Panic(_) => return Flow::Stops,
            Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
        Flow::Continues
    }

    fn branch(
        &mut self,
        base: Facts,
        assumption: Option<(LocalId, Truth)>,
        code: &Block,
    ) -> (Facts, Flow) {
        let mut facts = base;
        if let Some((condition, truth)) = assumption {
            facts.assume(condition, truth);
        }
        let saved = mem::replace(&mut self.facts, facts);
        let flow = self.block(code);
        (mem::replace(&mut self.facts, saved), flow)
    }

    fn split(&mut self, condition: LocalId, then: &Block, otherwise: &Block) -> Flow {
        let before = self.facts.clone();
        let (yes, yes_flow) = self.branch(before.clone(), Some((condition, Truth::Holds)), then);
        let mut no_base = before;
        no_base.ensure_next(yes.next);
        let (no, no_flow) = self.branch(no_base, Some((condition, Truth::Fails)), otherwise);
        match (yes_flow, no_flow) {
            (Flow::Continues, Flow::Continues) => {
                self.facts = Facts::merge(&yes, &no);
                Flow::Continues
            }
            (Flow::Continues, Flow::Stops) => {
                self.facts = yes;
                Flow::Continues
            }
            (Flow::Stops, Flow::Continues) => {
                self.facts = no;
                Flow::Continues
            }
            (Flow::Stops, Flow::Stops) => {
                self.facts = Facts::merge(&yes, &no);
                Flow::Stops
            }
        }
    }

    fn switch(&mut self, cases: &[Block]) -> Flow {
        let before = self.facts.clone();
        let mut next = before.next;
        let mut merged: Option<Facts> = None;
        for case in cases {
            let mut base = before.clone();
            base.ensure_next(next);
            let (result, flow) = self.branch(base, None, case);
            next = next.max(result.next);
            if flow == Flow::Stops {
                continue;
            }
            match merged {
                None => merged = Some(result),
                Some(current) => {
                    next = next.max(current.next);
                    let combined = Facts::merge(&current, &result);
                    next = next.max(combined.next);
                    merged = Some(combined);
                }
            }
        }
        match merged {
            Some(facts) => {
                self.facts = facts;
                Flow::Continues
            }
            None if cases.is_empty() => Flow::Continues,
            None => Flow::Stops,
        }
    }

    fn loop_body(&mut self, label: LabelId, body: &Block) {
        let assigned = assigned_in(body);
        let mut entry = self.facts.clone();
        entry.forget(&assigned);
        self.labels.push((label, None));
        let saved = mem::replace(&mut self.facts, entry.clone());
        let _flow = self.block(body);
        self.facts = entry;
        self.labels.pop();
        drop(saved);
    }

    /// A labeled block runs once. The facts after it are those that reach its end or a break out
    /// of it, on every such way.
    fn labeled_body(&mut self, label: LabelId, body: &Block) {
        let before = self.facts.clone();
        self.labels.push((label, Some(Vec::new())));
        let saved = mem::replace(&mut self.facts, before.clone());
        let flow = self.block(body);
        let fallthrough = (flow == Flow::Continues).then(|| self.facts.clone());
        let collected = self.labels.pop().and_then(|(_, states)| states);
        self.facts = before.clone();
        let breaks = collected.unwrap_or_default();
        let mut merged = fallthrough;
        for state in breaks {
            merged = Some(match merged {
                Some(current) => Facts::merge(&current, &state),
                None => state,
            });
        }
        if let Some(facts) = merged {
            self.facts = facts;
        }
        drop(saved);
    }

    /// Records the facts at a `break` of the labeled block with `label`, if one is around it.
    fn break_facts(&mut self, label: LabelId) {
        let found = self
            .labels
            .iter_mut()
            .rev()
            .find(|(other, _)| *other == label);
        if let Some((_, Some(states))) = found {
            states.push(self.facts.clone());
        }
    }

    /// A `Stopped` may fall through from its `then` block, which can change any local that it
    /// sets, and it gives new values to `value` and `signal`. Walk `then` for its own facts, and
    /// after it forget everything that it or the `Stopped` changed.
    fn stopped(&mut self, value: LocalId, signal: LocalId, then: &Block) {
        let mut given = BTreeSet::new();
        given.insert(value);
        given.insert(signal);
        let mut changed = assigned_in(then);
        changed.extend(given.iter().copied());
        let before = self.facts.clone();
        let mut entry = before.clone();
        entry.forget(&given);
        let saved = mem::replace(&mut self.facts, entry);
        let _flow = self.block(then);
        self.facts = before;
        self.facts.forget(&changed);
        drop(saved);
    }

    fn let_value(&mut self, local: LocalId, value: &Value) {
        match value {
            Value::Copy(from) => {
                let key = match self.facts.key_of(*from) {
                    Some(key) => key,
                    None => self.facts.fresh_key(),
                };
                self.facts.set_local(local, key);
            }
            Value::Number(raw) => {
                let key = self.facts.fresh_key();
                self.facts.set_constant(key, *raw);
                self.facts.set_local(local, key);
            }
            Value::Arithmetic { .. } => self.arithmetic(local, value),
            Value::Negate {
                number,
                operand,
                place: _,
            } => self.negate(local, *number, *operand),
            Value::Compare { .. } => self.compare(local, value),
            Value::Not(operand) => {
                let key = self.facts.fresh_key();
                let truth = self.facts.key_of(*operand).map(TruthSource::Not);
                self.facts.set_truth(key, truth);
                self.facts.set_local(local, key);
            }
            Value::Convert { from, to, operand } => self.convert(local, *from, *to, *operand),
            Value::Length(array) => {
                let key = match self.facts.key_of(*array) {
                    Some(array) => self.facts.length_key(array),
                    None => self.facts.fresh_key(),
                };
                self.facts.set_local(local, key);
            }
            Value::Bits {
                operator,
                number,
                left: _,
                right,
            } => self.bits(local, *operator, *number, *right),
            Value::Wrapping { .. }
            | Value::Float { .. }
            | Value::Static(_)
            | Value::Global(_)
            | Value::Call(..)
            | Value::CallClosure(..)
            | Value::Runtime(..)
            | Value::New { .. }
            | Value::Reusable { .. }
            | Value::Closure(..)
            | Value::Array(_)
            | Value::Field(..)
            | Value::Tag(_)
            | Value::Element(..)
            | Value::Types(_)
            | Value::Token(_) => {
                let key = self.facts.fresh_key();
                self.facts.set_local(local, key);
            }
        }
    }

    fn compare(&mut self, local: LocalId, value: &Value) {
        let Value::Compare {
            operator,
            compared,
            left,
            right,
        } = value
        else {
            return;
        };
        let key = self.facts.fresh_key();
        let (left_key, right_key) = (self.facts.key_of(*left), self.facts.key_of(*right));
        let mut known = None;
        let truth = match (compared, left_key, right_key) {
            (Compared::Number(number), Some(left), Some(right)) => {
                known = self.facts.comparison_truth(*operator, *number, left, right);
                Some(TruthSource::Number {
                    operator: *operator,
                    number: *number,
                    left,
                    right,
                })
            }
            (Compared::Word, Some(left), Some(right)) => Some(TruthSource::Word {
                operator: *operator,
                left,
                right,
            }),
            (Compared::Number(_) | Compared::Word, Some(_) | None, Some(_) | None)
            | (Compared::Text, _, _) => None,
        };
        self.facts.set_truth(key, truth);
        self.facts.set_local(local, key);
        if let Some(truth) = known {
            self.safety
                .record(local, SafetyEntry::none().mark_known(truth));
        }
    }

    fn arithmetic(&mut self, local: LocalId, value: &Value) {
        let Value::Arithmetic {
            operator,
            number,
            left,
            right,
            place: _,
        } = value
        else {
            return;
        };
        let (left_key, right_key) = (self.facts.key_of(*left), self.facts.key_of(*right));
        let (overflow_safe, divisor_nonzero) = match operator {
            Operator::Add | Operator::Subtract | Operator::Multiply => {
                let range = match (left_key, right_key) {
                    (Some(left), Some(right)) => match (
                        self.facts.interval(left, *number),
                        self.facts.interval(right, *number),
                    ) {
                        (Some(a), Some(b)) => result_interval(*operator, a, b),
                        _ => None,
                    },
                    _ => None,
                };
                let safe = range.is_some_and(|range| fits(*number, range));
                let key = self.facts.fresh_key();
                self.facts.record_range(key, *number, range);
                self.facts.set_local(local, key);
                (safe, false)
            }
            Operator::Divide | Operator::Remainder => {
                let left_interval = left_key.and_then(|key| self.facts.interval(key, *number));
                let right_interval = right_key.and_then(|key| self.facts.interval(key, *number));
                let nonzero =
                    right_interval.is_some_and(|range| !range.is_empty() && !range.contains(0));
                let may_trap = match signed_min(*number) {
                    None => false,
                    Some(min) => match (left_interval, right_interval) {
                        (Some(a), Some(b)) => {
                            !a.is_empty() && !b.is_empty() && a.contains(min) && b.contains(-1)
                        }
                        (Some(_) | None, None) | (None, Some(_)) => true,
                    },
                };
                let key = self.facts.fresh_key();
                self.facts.set_local(local, key);
                (!may_trap, nonzero)
            }
        };
        let mut entry = SafetyEntry::none();
        if overflow_safe {
            entry = entry.mark_overflow();
        }
        if divisor_nonzero {
            entry = entry.mark_divisor();
        }
        self.safety.record(local, entry);
    }

    fn negate(&mut self, local: LocalId, number: NumberType, operand: LocalId) {
        let range = self
            .facts
            .key_of(operand)
            .and_then(|key| self.facts.interval(key, number))
            .and_then(negate_interval);
        let safe = range.is_some_and(|range| fits(number, range));
        let key = self.facts.fresh_key();
        self.facts.record_range(key, number, range);
        self.facts.set_local(local, key);
        let entry = if safe {
            SafetyEntry::none().mark_overflow()
        } else {
            SafetyEntry::none()
        };
        self.safety.record(local, entry);
    }

    fn convert(&mut self, local: LocalId, from: NumberType, to: NumberType, operand: LocalId) {
        let key = self.facts.fresh_key();
        if whole(from).is_some()
            && whole(to).is_some()
            && let Some(operand) = self.facts.key_of(operand)
            && let Some(range) = self.facts.interval(operand, from)
            && fits(to, range)
        {
            self.facts.record_range(key, to, Some(range));
        }
        self.facts.set_local(local, key);
    }

    fn bits(
        &mut self,
        local: LocalId,
        operator: asterion_mir::BitOperator,
        number: NumberType,
        right: LocalId,
    ) {
        let key = self.facts.fresh_key();
        self.facts.set_local(local, key);
        let shifts = matches!(
            operator,
            asterion_mir::BitOperator::ShiftLeft | asterion_mir::BitOperator::ShiftRight
        );
        if !shifts {
            return;
        }
        let Some(bits) = whole(number).map(|shape| shape.bits) else {
            return;
        };
        let safe = self
            .facts
            .key_of(right)
            .and_then(|right| self.facts.interval(right, NumberType::Usize))
            .is_some_and(|range| {
                !range.is_empty() && range.low >= 0 && range.high < i128::from(bits)
            });
        if safe {
            self.safety.record(local, SafetyEntry::none().mark_shift());
        }
    }
}

/// The locals that a `Set` changes anywhere in a block.
fn assigned_in(block: &Block) -> BTreeSet<LocalId> {
    let mut assigned = BTreeSet::new();
    for statement in &block.0 {
        if let Statement::Set(local, _) = statement {
            assigned.insert(*local);
        }
        for inner in blocks::inner_blocks(statement) {
            assigned.extend(assigned_in(inner));
        }
    }
    assigned
}

#[cfg(test)]
mod tests {
    use super::analyze;
    use asterion_abi::NumberType;
    use asterion_mir::{
        BitOperator, Block, Class, Compared, Comparison, Convention, Function, Local, LocalId,
        Operator, Statement, Value,
    };

    const I64: NumberType = NumberType::I64;

    fn local(name: &str) -> Local {
        Local {
            name: name.to_owned(),
            class: Class::Number,
        }
    }

    fn function(locals: usize, body: Vec<Statement>) -> Function {
        Function {
            name: "test".to_owned(),
            convention: Convention::Code,
            parameters: Vec::new(),
            locals: (0..locals)
                .map(|position| local(&format!("l{position}")))
                .collect(),
            body: Block(body),
        }
    }

    fn arithmetic(operator: Operator, number: NumberType, left: LocalId, right: LocalId) -> Value {
        Value::Arithmetic {
            operator,
            number,
            left,
            right,
            place: None,
        }
    }

    fn compare(operator: Comparison, number: NumberType, left: LocalId, right: LocalId) -> Value {
        Value::Compare {
            operator,
            compared: Compared::Number(number),
            left,
            right,
        }
    }

    // [TYP-43]
    #[test]
    fn a_compare_bounds_the_value_in_the_arm_where_it_holds() {
        let function = function(
            7,
            vec![
                Statement::Let(LocalId(2), Value::Number(1)),
                Statement::Let(
                    LocalId(3),
                    compare(Comparison::Less, I64, LocalId(0), LocalId(1)),
                ),
                Statement::If {
                    condition: LocalId(3),
                    then: Block(vec![
                        Statement::Let(
                            LocalId(4),
                            arithmetic(Operator::Add, I64, LocalId(0), LocalId(2)),
                        ),
                        Statement::Let(
                            LocalId(5),
                            arithmetic(Operator::Subtract, I64, LocalId(0), LocalId(2)),
                        ),
                    ]),
                    otherwise: Block(vec![Statement::Let(
                        LocalId(6),
                        arithmetic(Operator::Add, I64, LocalId(0), LocalId(2)),
                    )]),
                },
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(LocalId(4)).overflow_safe());
        assert!(!safety.of(LocalId(5)).overflow_safe());
        assert!(!safety.of(LocalId(6)).overflow_safe());
    }

    // [TYP-43]
    #[test]
    fn constants_show_when_an_operation_fits_and_when_it_does_not() {
        let function = function(
            9,
            vec![
                Statement::Let(LocalId(0), Value::Number(100)),
                Statement::Let(LocalId(1), Value::Number(27)),
                Statement::Let(
                    LocalId(2),
                    arithmetic(Operator::Add, NumberType::I8, LocalId(0), LocalId(1)),
                ),
                Statement::Let(LocalId(3), Value::Number(127)),
                Statement::Let(LocalId(4), Value::Number(1)),
                Statement::Let(
                    LocalId(5),
                    arithmetic(Operator::Add, NumberType::I8, LocalId(3), LocalId(4)),
                ),
                Statement::Let(LocalId(6), Value::Number(0)),
                Statement::Let(LocalId(7), Value::Copy(LocalId(0))),
                Statement::Let(
                    LocalId(8),
                    arithmetic(Operator::Multiply, I64, LocalId(7), LocalId(6)),
                ),
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(LocalId(2)).overflow_safe());
        assert!(!safety.of(LocalId(5)).overflow_safe());
        assert!(safety.of(LocalId(8)).overflow_safe());
    }

    // [TYP-43]
    #[test]
    fn zero_and_one_make_an_operation_that_cannot_fail() {
        let function = function(
            8,
            vec![
                Statement::Let(LocalId(1), Value::Number(0)),
                Statement::Let(LocalId(2), Value::Number(1)),
                Statement::Let(LocalId(3), Value::Number(2)),
                Statement::Let(
                    LocalId(4),
                    arithmetic(Operator::Add, I64, LocalId(0), LocalId(1)),
                ),
                Statement::Let(
                    LocalId(5),
                    arithmetic(Operator::Multiply, I64, LocalId(0), LocalId(1)),
                ),
                Statement::Let(
                    LocalId(6),
                    arithmetic(Operator::Multiply, I64, LocalId(0), LocalId(2)),
                ),
                Statement::Let(
                    LocalId(7),
                    arithmetic(Operator::Multiply, I64, LocalId(0), LocalId(3)),
                ),
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(LocalId(4)).overflow_safe());
        assert!(safety.of(LocalId(5)).overflow_safe());
        assert!(safety.of(LocalId(6)).overflow_safe());
        assert!(!safety.of(LocalId(7)).overflow_safe());
    }

    // [TYP-43]
    #[test]
    fn a_value_from_an_array_length_bounds_its_conversion_but_not_usize() {
        let function = function(
            9,
            vec![
                Statement::Let(LocalId(1), Value::Length(LocalId(0))),
                Statement::Let(
                    LocalId(2),
                    Value::Convert {
                        from: NumberType::Usize,
                        to: NumberType::I64,
                        operand: LocalId(1),
                    },
                ),
                Statement::Let(LocalId(3), Value::Number(1)),
                Statement::Let(LocalId(4), Value::Number(2048)),
                Statement::Let(
                    LocalId(5),
                    arithmetic(Operator::Add, I64, LocalId(2), LocalId(3)),
                ),
                Statement::Let(
                    LocalId(6),
                    arithmetic(Operator::Multiply, I64, LocalId(2), LocalId(4)),
                ),
                Statement::Let(
                    LocalId(7),
                    arithmetic(
                        Operator::Subtract,
                        NumberType::Usize,
                        LocalId(1),
                        LocalId(3),
                    ),
                ),
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(LocalId(5)).overflow_safe());
        assert!(!safety.of(LocalId(6)).overflow_safe());
        assert!(!safety.of(LocalId(7)).overflow_safe());
    }

    // [TYP-43]
    #[test]
    fn division_and_negation_checks_use_the_bounds_they_see() {
        let function = function(
            8,
            vec![
                Statement::Let(LocalId(2), Value::Number(0)),
                Statement::Let(LocalId(3), Value::Number(1)),
                Statement::Let(LocalId(4), Value::Number((-1_i64).cast_unsigned())),
                Statement::Let(
                    LocalId(5),
                    arithmetic(Operator::Divide, NumberType::I32, LocalId(0), LocalId(4)),
                ),
                Statement::Let(
                    LocalId(6),
                    Value::Compare {
                        operator: Comparison::Greater,
                        compared: Compared::Number(NumberType::I32),
                        left: LocalId(0),
                        right: LocalId(2),
                    },
                ),
                Statement::If {
                    condition: LocalId(6),
                    then: Block(vec![Statement::Let(
                        LocalId(7),
                        Value::Negate {
                            number: NumberType::I32,
                            operand: LocalId(0),
                            place: None,
                        },
                    )]),
                    otherwise: Block::default(),
                },
                Statement::Let(
                    LocalId(1),
                    arithmetic(Operator::Divide, NumberType::I32, LocalId(0), LocalId(3)),
                ),
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(LocalId(5)).divisor_nonzero());
        assert!(!safety.of(LocalId(5)).overflow_safe());
        assert!(safety.of(LocalId(7)).overflow_safe());
        assert!(safety.of(LocalId(1)).overflow_safe());
        assert!(safety.of(LocalId(1)).divisor_nonzero());
    }

    // [TYP-48]
    #[test]
    fn a_shift_whose_count_is_a_small_constant_needs_no_check() {
        let function = function(
            5,
            vec![
                Statement::Let(LocalId(1), Value::Number(7)),
                Statement::Let(LocalId(2), Value::Number(8)),
                Statement::Let(
                    LocalId(3),
                    Value::Bits {
                        operator: BitOperator::ShiftLeft,
                        number: NumberType::U8,
                        left: LocalId(0),
                        right: LocalId(1),
                    },
                ),
                Statement::Let(
                    LocalId(4),
                    Value::Bits {
                        operator: BitOperator::ShiftLeft,
                        number: NumberType::U8,
                        left: LocalId(0),
                        right: LocalId(2),
                    },
                ),
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(LocalId(3)).shift_safe());
        assert!(!safety.of(LocalId(4)).shift_safe());
    }

    // [TYP-43]
    #[test]
    fn a_loop_forgets_a_value_that_its_body_changes() {
        let function = function(
            4,
            vec![
                Statement::Let(LocalId(1), Value::Number(0)),
                Statement::Let(LocalId(2), Value::Number(1)),
                Statement::Loop(
                    asterion_mir::LabelId(0),
                    Block(vec![
                        Statement::Let(
                            LocalId(3),
                            arithmetic(Operator::Add, I64, LocalId(1), LocalId(2)),
                        ),
                        Statement::Set(LocalId(1), LocalId(3)),
                    ]),
                ),
            ],
        );
        let safety = analyze(&function);
        assert!(!safety.of(LocalId(3)).overflow_safe());
    }

    // [EXP-19]
    #[test]
    fn a_comparison_that_already_holds_is_known_in_the_arm() {
        let function = function(
            7,
            vec![
                Statement::Let(
                    LocalId(2),
                    compare(Comparison::Less, I64, LocalId(0), LocalId(1)),
                ),
                Statement::If {
                    condition: LocalId(2),
                    then: Block(vec![
                        Statement::Let(
                            LocalId(3),
                            compare(Comparison::Less, I64, LocalId(0), LocalId(1)),
                        ),
                        Statement::Let(
                            LocalId(4),
                            compare(Comparison::LessOrEqual, I64, LocalId(0), LocalId(1)),
                        ),
                        Statement::Let(
                            LocalId(5),
                            compare(Comparison::Greater, I64, LocalId(0), LocalId(1)),
                        ),
                    ]),
                    otherwise: Block(vec![Statement::Let(
                        LocalId(6),
                        compare(Comparison::Less, I64, LocalId(0), LocalId(1)),
                    )]),
                },
            ],
        );
        let safety = analyze(&function);
        assert_eq!(
            safety.of(LocalId(3)).known(),
            Some(crate::facts::Truth::Holds)
        );
        assert_eq!(
            safety.of(LocalId(4)).known(),
            Some(crate::facts::Truth::Holds)
        );
        assert_eq!(
            safety.of(LocalId(5)).known(),
            Some(crate::facts::Truth::Fails)
        );
        assert_eq!(
            safety.of(LocalId(6)).known(),
            Some(crate::facts::Truth::Fails)
        );
    }

    // [EXP-42]
    #[test]
    fn two_lengths_of_the_same_array_are_the_same_value() {
        let first = function(
            7,
            vec![
                Statement::Let(LocalId(1), Value::Number(1)),
                Statement::Let(LocalId(2), Value::Length(LocalId(0))),
                Statement::Let(
                    LocalId(3),
                    compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(2)),
                ),
                Statement::If {
                    condition: LocalId(3),
                    then: Block(vec![
                        Statement::Let(LocalId(4), Value::Length(LocalId(0))),
                        Statement::Let(
                            LocalId(5),
                            compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(4)),
                        ),
                    ]),
                    otherwise: Block::default(),
                },
            ],
        );
        let safety = analyze(&first);
        assert_eq!(
            safety.of(LocalId(5)).known(),
            Some(crate::facts::Truth::Holds)
        );

        let changed = function(
            8,
            vec![
                Statement::Let(LocalId(1), Value::Number(1)),
                Statement::Let(LocalId(2), Value::Length(LocalId(0))),
                Statement::Let(
                    LocalId(6),
                    Value::New {
                        tag: 0,
                        fields: vec![],
                    },
                ),
                Statement::Set(LocalId(0), LocalId(6)),
                Statement::Let(
                    LocalId(3),
                    compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(2)),
                ),
                Statement::If {
                    condition: LocalId(3),
                    then: Block(vec![
                        Statement::Let(LocalId(4), Value::Length(LocalId(0))),
                        Statement::Let(
                            LocalId(5),
                            compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(4)),
                        ),
                    ]),
                    otherwise: Block::default(),
                },
            ],
        );
        let safety = analyze(&changed);
        assert_eq!(safety.of(LocalId(5)).known(), None);
    }

    // [EXP-19]
    #[test]
    fn a_labeled_block_keeps_the_facts_that_reach_its_break() {
        let function = function(
            7,
            vec![
                Statement::Labeled(
                    asterion_mir::LabelId(0),
                    Block(vec![
                        Statement::Let(LocalId(1), Value::Length(LocalId(0))),
                        Statement::Break(asterion_mir::LabelId(0)),
                    ]),
                ),
                Statement::Let(LocalId(2), Value::Length(LocalId(0))),
                Statement::Let(
                    LocalId(3),
                    compare(Comparison::Equal, NumberType::Usize, LocalId(1), LocalId(2)),
                ),
            ],
        );
        let safety = analyze(&function);
        assert_eq!(
            safety.of(LocalId(3)).known(),
            Some(crate::facts::Truth::Holds)
        );
    }

    // [TYP-43]
    #[test]
    fn a_stopped_block_forgets_what_its_then_block_sets_and_walks_then() {
        let function = function(
            7,
            vec![
                Statement::Let(LocalId(0), Value::Number(0)),
                Statement::Let(LocalId(1), Value::Number(1)),
                Statement::Let(LocalId(2), Value::Number(127)),
                Statement::Stopped {
                    value: LocalId(5),
                    signal: LocalId(6),
                    then: Block(vec![
                        Statement::Let(
                            LocalId(3),
                            arithmetic(Operator::Add, NumberType::I8, LocalId(0), LocalId(1)),
                        ),
                        Statement::Set(LocalId(0), LocalId(2)),
                    ]),
                },
                Statement::Let(
                    LocalId(4),
                    arithmetic(Operator::Add, NumberType::I8, LocalId(0), LocalId(1)),
                ),
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(LocalId(3)).overflow_safe());
        assert!(!safety.of(LocalId(4)).overflow_safe());
    }
}
