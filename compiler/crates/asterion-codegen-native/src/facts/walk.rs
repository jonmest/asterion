//! Walks the structured blocks of one function and records what each `Let` may leave out.

use std::collections::BTreeSet;
use std::mem;

use asterion_mir::ownership;
use asterion_mir::{Block, Function, Homes, LabelId, LocalId, Statement, Value};

use super::key::{Facts, Truth, TruthSource};
use super::leaving::Home;
use super::loops::{assigned_in, changed_arrays_in, header_for_loop, join_header, top_header};
use super::safety::Safety;

/// Finds the facts of one function.
pub(crate) fn analyze(function: &Function) -> Safety {
    let mut analysis = Analysis {
        facts: Facts::new(function.locals.len()),
        safety: Safety::default(),
        labels: Vec::new(),
        homes: Homes::of(function),
        around: Vec::new(),
        last_call: None,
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
pub(super) struct Analysis {
    pub(super) facts: Facts,
    pub(super) safety: Safety,
    /// The labels around the current statement.
    labels: Vec<LabelScope>,
    /// Where the locals of the function are at home.
    homes: Homes,
    /// The blocks around the current statement, the innermost last.
    around: Vec<Home>,
    /// The local of the last value that gives a stop signal, which a `Stopped` zeroes.
    last_call: Option<LocalId>,
}

/// A label around the current statement; a labeled block collects the facts at each break, and a
/// loop does not.
struct LabelScope {
    label: LabelId,
    /// How many blocks are around it.
    outside: usize,
    breaks: Option<Vec<Facts>>,
    /// The facts at a `Continue` to that label, for a loop.
    continues: Option<Vec<Facts>>,
}

impl Analysis {
    fn block(&mut self, block: &Block) -> Flow {
        self.around.push(Home {
            locals: BTreeSet::new(),
            start: self.facts.clone(),
        });
        let mut stays = self.homes.in_block(block);
        let mut flow = Flow::Continues;
        for (position, statement) in block.0.iter().enumerate() {
            if let Some(home) = self.around.last_mut() {
                home.locals.extend(stays.begin(position));
            }
            flow = self.statement(statement);
            if flow == Flow::Stops {
                break;
            }
            if let Some(home) = self.around.last_mut() {
                home.forget(&stays.end(position), &mut self.facts);
            }
        }
        if let Some(home) = self.around.pop() {
            home.leave(&mut self.facts);
        }
        flow
    }

    fn statement(&mut self, statement: &Statement) -> Flow {
        match statement {
            Statement::Let(local, value) => {
                if ownership::gives_signal(value) {
                    self.last_call = Some(*local);
                }
                self.let_value(*local, value);
            }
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
            statement @ (Statement::TrySet { .. } | Statement::TryPush { .. }) => {
                self.try_statement(statement);
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => return self.split(*condition, then, otherwise),
            Statement::Switch { value: _, cases } => return self.switch(cases),
            Statement::Loop(label, body) => self.loop_body(*label, body),
            Statement::Labeled(label, body) => return self.labeled_body(*label, body),
            Statement::Stopped {
                value,
                signal,
                then,
            } => self.stopped(*value, *signal, then),
            Statement::Break(label) => {
                self.break_facts(*label);
                return Flow::Stops;
            }
            Statement::Continue(label) => {
                self.continue_facts(*label);
                return Flow::Stops;
            }
            Statement::Return(_) | Statement::Unwind { .. } | Statement::Panic(..) => {
                return Flow::Stops;
            }
            Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::SetField { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
        Flow::Continues
    }

    /// `TrySet` and `TryPush` change their array and give two new locals.
    fn try_statement(&mut self, statement: &Statement) {
        if let Statement::TrySet {
            changed,
            result,
            array,
            ..
        }
        | Statement::TryPush {
            changed,
            result,
            array,
            ..
        } = statement
        {
            self.safety.clear(*changed);
            self.safety.clear(*result);
            let changed_key = self.facts.fresh_key();
            self.facts.set_local(*changed, changed_key);
            let array_key = self.facts.key_of(*array);
            if let Some(key) = array_key {
                self.facts.changed_array(key);
            }
            let key = array_key.unwrap_or_else(|| self.facts.fresh_key());
            self.facts.set_local(*result, key);
        }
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

    /// Goes on with what several ways know.
    fn meet(&mut self, ways: Vec<Facts>) {
        if let Some(facts) = Facts::meet(ways) {
            self.facts = facts;
        }
    }

    fn split(&mut self, condition: LocalId, then: &Block, otherwise: &Block) -> Flow {
        let before = self.facts.clone();
        let (yes, yes_flow) = self.branch(before.clone(), Some((condition, Truth::Holds)), then);
        let mut no_base = before;
        no_base.ensure_next(yes.next);
        let (no, no_flow) = self.branch(no_base, Some((condition, Truth::Fails)), otherwise);
        match (yes_flow, no_flow) {
            (Flow::Continues, Flow::Continues) => {
                self.meet(vec![yes, no]);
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
                self.meet(vec![yes, no]);
                Flow::Stops
            }
        }
    }

    fn switch(&mut self, cases: &[Block]) -> Flow {
        let before = self.facts.clone();
        let mut next = before.next;
        let mut ways = Vec::new();
        for case in cases {
            let mut base = before.clone();
            base.ensure_next(next);
            let (result, flow) = self.branch(base, None, case);
            next = next.max(result.next);
            if flow == Flow::Continues {
                ways.push(result);
            }
        }
        match Facts::meet(ways) {
            Some(facts) => {
                self.facts = facts;
                self.facts.ensure_next(next);
                Flow::Continues
            }
            None if cases.is_empty() => Flow::Continues,
            None => Flow::Stops,
        }
    }

    fn loop_body(&mut self, label: LabelId, body: &Block) {
        let assigned = assigned_in(body);
        let arrays = changed_arrays_in(body);
        let mut after = self.facts.clone();
        for array in &arrays {
            if let Some(key) = after.key_of(*array) {
                after.changed_array(key);
            }
        }
        after.forget(&assigned);
        let (initial, keys) = header_for_loop(&self.facts, &assigned, &arrays);
        let stable = initial.next;
        let saved = self.safety.clone();
        let mut header = initial;
        let mut settled = false;
        let mut next = after.next;
        for _ in 0..8 {
            let before = header.clone();
            self.facts = before.clone();
            let (flow, backs, _exits) = self.walk_loop(label, body);
            next = next.max(self.facts.next);
            let mut ways = backs;
            if flow == Flow::Continues {
                ways.push(self.facts.clone());
            }
            if ways.is_empty() {
                settled = true;
                break;
            }
            let joined = join_header(&before, &ways, stable);
            let same = joined.locals == before.locals && joined.info == before.info;
            header = joined;
            if same {
                settled = true;
                break;
            }
        }
        if !settled {
            header = top_header(&header, &keys);
        }
        self.safety = saved;
        self.facts = header;
        drop(self.walk_loop(label, body));
        next = next.max(self.facts.next);
        self.facts = after;
        self.facts.ensure_next(next);
    }

    /// Walks a loop body once, with the ways that go back and the ways that leave.
    fn walk_loop(&mut self, label: LabelId, body: &Block) -> (Flow, Vec<Facts>, Vec<Facts>) {
        self.labels.push(LabelScope {
            label,
            outside: self.around.len(),
            breaks: Some(Vec::new()),
            continues: Some(Vec::new()),
        });
        let flow = self.block(body);
        let scope = self.labels.pop();
        let continues = scope
            .as_ref()
            .and_then(|scope| scope.continues.clone())
            .unwrap_or_default();
        let breaks = scope.and_then(|scope| scope.breaks).unwrap_or_default();
        (flow, continues, breaks)
    }

    /// A labeled block runs once. The facts after it are those that reach its end or a break out
    /// of it, on every such way.
    fn labeled_body(&mut self, label: LabelId, body: &Block) -> Flow {
        let before = self.facts.clone();
        self.labels.push(LabelScope {
            label,
            outside: self.around.len(),
            breaks: Some(Vec::new()),
            continues: None,
        });
        let saved = mem::replace(&mut self.facts, before.clone());
        let flow = self.block(body);
        let mut next = self.facts.next.max(before.next);
        let fallthrough = (flow == Flow::Continues).then(|| self.facts.clone());
        let collected = self.labels.pop().and_then(|scope| scope.breaks);
        self.facts = before.clone();
        let ways = fallthrough.into_iter();
        let ways: Vec<_> = ways.chain(collected.unwrap_or_default()).collect();
        for way in &ways {
            next = next.max(way.next);
        }
        drop(saved);
        if let Some(facts) = Facts::meet(ways) {
            self.facts = facts;
            self.facts.ensure_next(next);
            Flow::Continues
        } else {
            self.facts.ensure_next(next);
            Flow::Stops
        }
    }

    /// Records the facts at a `break` of the labeled block with `label`, if one is around it.
    fn break_facts(&mut self, label: LabelId) {
        let found = self
            .labels
            .iter_mut()
            .rev()
            .find(|scope| scope.label == label);
        if let Some(LabelScope {
            breaks: Some(states),
            outside,
            ..
        }) = found
        {
            let mut facts = self.facts.clone();
            for home in self.around.iter().skip(*outside).rev() {
                home.leave(&mut facts);
            }
            states.push(facts);
        }
    }

    /// Records the facts at a `continue` of the loop with `label`, if one is around it.
    fn continue_facts(&mut self, label: LabelId) {
        let found = self
            .labels
            .iter_mut()
            .rev()
            .find(|scope| scope.label == label);
        if let Some(LabelScope {
            continues: Some(states),
            outside,
            ..
        }) = found
        {
            let mut facts = self.facts.clone();
            for home in self.around.iter().skip(*outside).rev() {
                home.leave(&mut facts);
            }
            states.push(facts);
        }
    }

    /// A `Stopped` may fall through from its `then` block, which can change any local that it
    /// sets, and it gives new values to `value` and `signal`. Walk `then` for its own facts, and
    /// after it forget everything that it or the `Stopped` changed.
    fn stopped(&mut self, value: LocalId, signal: LocalId, then: &Block) {
        let call = self.last_call.take();
        // Then the code goes on only if nothing stopped, with all that is known. Most ways out are of
        // this kind, and a function with requests has one after nearly every value.
        if only_leaves(then) {
            return;
        }
        let mut given = BTreeSet::from([value, signal]);
        given.extend(call);
        let before = self.facts.clone();
        self.facts.forget(&given);
        let flow = self.block(then);
        let next = self.facts.next;
        self.facts = before;
        self.facts.ensure_next(next);
        if flow == Flow::Stops {
            // A `break` out of the block: here, too, the code goes on only if nothing stopped.
            return;
        }
        if let Some(call) = call {
            self.safety.clear(call);
        }
        let mut changed = assigned_in(then);
        changed.extend(given);
        for array in &changed_arrays_in(then) {
            if let Some(key) = self.facts.key_of(*array) {
                self.facts.changed_array(key);
            }
        }
        self.facts.forget(&changed);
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
                number, operand, ..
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
            Value::Runtime(..) => self.runtime_value(local, value),
            Value::Absent
            | Value::Wrapping { .. }
            | Value::Float { .. }
            | Value::Count { .. }
            | Value::Static(_)
            | Value::Global(_)
            | Value::Call(..)
            | Value::CallClosure(..)
            | Value::New { .. }
            | Value::Closure(..)
            | Value::Array(_)
            | Value::ArrayWide { .. }
            | Value::Field(..)
            | Value::Further(..)
            | Value::Tag(_)
            | Value::Element(..)
            | Value::ElementWide { .. }
            | Value::Types(_)
            | Value::Token(_) => self.fresh_local(local),
        }
    }

    /// A local whose value the facts know nothing about.
    fn fresh_local(&mut self, local: LocalId) {
        let key = self.facts.fresh_key();
        self.facts.set_local(local, key);
    }
    fn runtime_value(&mut self, local: LocalId, value: &Value) {
        if let Some(array) = ownership::changes_argument(value)
            && let Some(key) = self.facts.key_of(array)
        {
            self.facts.changed_array(key);
        }
        let key = self.facts.fresh_key();
        self.facts.set_local(local, key);
    }
}

/// Whether the code after a stop only lets go of values and leaves the function.
fn only_leaves(Block(then): &Block) -> bool {
    then.iter()
        .all(|statement| matches!(statement, Statement::Drop(_) | Statement::Unwind { .. }))
}

#[cfg(test)]
mod tests {
    use super::super::key::Facts;
    use super::super::safety::Safety;
    use super::{Analysis, Flow, analyze};
    use crate::facts::Truth;
    use asterion_abi::{NumberType, RuntimeFunction};
    use asterion_mir::{
        BitOperator, Block, Class, Compared, Comparison, Convention, Function, Local, LocalId,
        Operator, Statement, Unfit, Value,
    };
    use asterion_mir::{Holds, Taken};

    const I64: NumberType = NumberType::I64;

    fn local(name: &str) -> Local {
        Local {
            name: name.to_owned(),
            class: Class::Number,
            site: None,
            holds: Holds::Value,
        }
    }

    fn label(number: u32) -> asterion_mir::LabelId {
        asterion_mir::LabelId(number)
    }

    fn analysis(locals: usize) -> Analysis {
        Analysis {
            facts: Facts::new(locals),
            safety: Safety::default(),
            labels: Vec::new(),
            homes: asterion_mir::Homes::default(),
            around: Vec::new(),
            last_call: None,
        }
    }

    fn function(locals: usize, body: Vec<Statement>) -> Function {
        Function {
            name: "test".to_owned(),
            convention: Convention::Code,
            parameters: Vec::new(),
            taken: Taken::NOTHING,
            further: Vec::new(),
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
            unfit: Unfit::Panics(None),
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

    // [ARC-20]
    #[test]
    fn thousands_of_branches_do_not_each_copy_what_is_known() {
        let count = 40_000;
        let mut statements = Vec::new();
        for number in 0..count {
            statements.push(Statement::Let(LocalId(number), Value::Number(1)));
            statements.push(Statement::If {
                condition: LocalId(number),
                then: Block::default(),
                otherwise: Block::default(),
            });
        }
        let locals = (0..count).map(|_| local("number")).collect();
        let function = Function {
            name: "long".to_owned(),
            convention: Convention::Code,
            parameters: Vec::new(),
            taken: Taken::NOTHING,
            further: Vec::new(),
            locals,
            body: Block(statements),
        };
        analyze(&function);
    }

    // [ARC-20]
    #[test]
    fn thousands_of_arms_do_not_carry_along_what_the_ones_before_them_knew() {
        let count = 40_000;
        let mut arms = Vec::new();
        for number in 0..count {
            let (limit, is_less) = (LocalId(2 + number * 2), LocalId(3 + number * 2));
            let next = label(number + 1);
            arms.push(Statement::Labeled(
                next,
                Block(vec![
                    Statement::Let(limit, Value::Number(7)),
                    Statement::Let(is_less, compare(Comparison::Less, I64, LocalId(0), limit)),
                    Statement::If {
                        condition: is_less,
                        then: Block::default(),
                        otherwise: Block(vec![Statement::Break(next)]),
                    },
                    Statement::Set(LocalId(1), limit),
                    Statement::Break(label(0)),
                ]),
            ));
        }
        let locals = usize::try_from(2 + count * 2).unwrap();
        analyze(&function(
            locals,
            vec![Statement::Labeled(label(0), Block(arms))],
        ));
    }

    // [TYP-43]
    #[test]
    fn a_condition_from_a_block_says_after_it_what_it_was_made_from() {
        // `l2` is `l0 < 5`, which is computed in a block with `l1` and `l3`, its own locals.
        let is_less = Statement::Let(
            LocalId(3),
            compare(Comparison::Less, I64, LocalId(0), LocalId(1)),
        );
        let block = Block(vec![
            Statement::Let(LocalId(1), Value::Number(5)),
            is_less,
            Statement::Set(LocalId(2), LocalId(3)),
            Statement::Break(label(0)),
        ]);
        let add = |local| {
            Statement::Let(
                local,
                arithmetic(Operator::Add, I64, LocalId(0), LocalId(4)),
            )
        };
        let function = function(
            7,
            vec![
                Statement::Let(LocalId(4), Value::Number(100)),
                Statement::Declare(LocalId(2)),
                Statement::Labeled(label(0), block),
                Statement::If {
                    condition: LocalId(2),
                    then: Block(vec![add(LocalId(5))]),
                    otherwise: Block(vec![add(LocalId(6))]),
                },
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(LocalId(5)).overflow_safe());
        assert!(!safety.of(LocalId(6)).overflow_safe());
    }

    // [TYP-43]
    #[test]
    fn the_length_of_an_array_that_a_block_asked_for_is_the_same_after_it() {
        // `l1 < length` is known from the block, and `l1 >= length` is asked for after it.
        let function = function(
            6,
            vec![
                Statement::Labeled(
                    label(0),
                    Block(vec![
                        Statement::Let(LocalId(2), Value::Length(LocalId(0))),
                        Statement::Let(
                            LocalId(3),
                            compare(Comparison::Less, I64, LocalId(1), LocalId(2)),
                        ),
                        Statement::If {
                            condition: LocalId(3),
                            then: Block(vec![Statement::Break(label(0))]),
                            otherwise: Block(vec![Statement::Return(LocalId(1))]),
                        },
                    ]),
                ),
                Statement::Let(LocalId(4), Value::Length(LocalId(0))),
                Statement::Let(
                    LocalId(5),
                    compare(Comparison::GreaterOrEqual, I64, LocalId(1), LocalId(4)),
                ),
            ],
        );
        let safety = analyze(&function);
        assert_eq!(safety.of(LocalId(5)).known(), Some(Truth::Fails));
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
                            unfit: Unfit::Panics(None),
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

    // [EXP-19]
    #[test]
    fn a_loop_body_and_a_stopped_block_leave_the_key_counter_past_their_keys() {
        let mut looped = analysis(0);
        let body = Block(vec![Statement::Let(LocalId(0), Value::Number(1))]);
        let _ = looped.block(&Block(vec![Statement::Loop(
            asterion_mir::LabelId(0),
            body,
        )]));
        assert_eq!(looped.facts.next, 1);
        let mut stopped = analysis(0);
        let then = Block(vec![Statement::Let(LocalId(0), Value::Number(1))]);
        let _ = stopped.block(&Block(vec![Statement::Stopped {
            value: LocalId(1),
            signal: LocalId(2),
            then,
        }]));
        assert_eq!(stopped.facts.next, 5);
    }

    // [EXP-19]
    #[test]
    fn a_labeled_block_with_no_way_out_stops_the_flow() {
        let mut analysis = analysis(1);
        let body = Block(vec![
            Statement::Let(LocalId(0), Value::Number(1)),
            Statement::Return(LocalId(0)),
        ]);
        let flow = analysis.block(&Block(vec![Statement::Labeled(
            asterion_mir::LabelId(0),
            body,
        )]));
        assert_eq!(flow, Flow::Stops);
        assert_eq!(analysis.facts.next, 2);
    }

    // [TYP-48]
    #[test]
    fn a_shift_count_reads_the_whole_word_of_a_raw_constant() {
        let function = function(
            3,
            vec![
                Statement::Let(LocalId(0), Value::Number(0)),
                Statement::Let(LocalId(1), Value::Number(1 << 53)),
                Statement::Let(
                    LocalId(2),
                    Value::Bits {
                        operator: BitOperator::ShiftLeft,
                        number: NumberType::U8,
                        left: LocalId(0),
                        right: LocalId(1),
                    },
                ),
            ],
        );
        let safety = analyze(&function);
        assert!(!safety.of(LocalId(2)).shift_safe());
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
        assert_eq!(safety.of(LocalId(3)).known(), Some(Truth::Holds));
        assert_eq!(safety.of(LocalId(4)).known(), Some(Truth::Holds));
        assert_eq!(safety.of(LocalId(5)).known(), Some(Truth::Fails));
        assert_eq!(safety.of(LocalId(6)).known(), Some(Truth::Fails));
    }

    // [EXP-42]
    #[test]
    fn a_call_that_changes_an_array_forgets_its_length_and_relations() {
        let function = function(
            10,
            vec![
                Statement::Let(LocalId(2), Value::Number(0)),
                Statement::Let(LocalId(3), Value::Length(LocalId(0))),
                Statement::Let(
                    LocalId(4),
                    compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(3)),
                ),
                Statement::If {
                    condition: LocalId(4),
                    then: Block(vec![
                        Statement::Let(
                            LocalId(5),
                            Value::Runtime(
                                RuntimeFunction::ArrayTakeOwned,
                                vec![LocalId(0), LocalId(2), LocalId(2)],
                            ),
                        ),
                        Statement::Let(LocalId(6), Value::Length(LocalId(0))),
                        Statement::Let(
                            LocalId(7),
                            compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(6)),
                        ),
                        Statement::Let(LocalId(8), Value::Element(LocalId(0), LocalId(1))),
                    ]),
                    otherwise: Block::default(),
                },
            ],
        );
        let safety = analyze(&function);
        assert_eq!(safety.of(LocalId(7)).known(), None);
    }

    // [EXP-42]
    #[test]
    fn a_call_that_changes_an_array_in_place_forgets_the_length_of_an_alias() {
        let function = function(
            8,
            vec![
                Statement::Let(LocalId(2), Value::Number(0)),
                Statement::Let(LocalId(3), Value::Copy(LocalId(0))),
                Statement::Let(LocalId(4), Value::Length(LocalId(0))),
                Statement::Let(
                    LocalId(5),
                    Value::Runtime(
                        RuntimeFunction::ArrayPushOwned,
                        vec![LocalId(0), LocalId(2)],
                    ),
                ),
                Statement::Let(LocalId(6), Value::Length(LocalId(3))),
                Statement::Let(
                    LocalId(7),
                    compare(Comparison::Equal, NumberType::Usize, LocalId(4), LocalId(6)),
                ),
            ],
        );
        let safety = analyze(&function);
        assert_eq!(safety.of(LocalId(7)).known(), None);
    }

    // [EXP-42]
    #[test]
    fn a_loop_that_holds_a_call_that_changes_an_array_forgets_its_length() {
        let function = function(
            8,
            vec![
                Statement::Let(LocalId(2), Value::Number(0)),
                Statement::Let(LocalId(3), Value::Length(LocalId(0))),
                Statement::Let(
                    LocalId(4),
                    compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(3)),
                ),
                Statement::If {
                    condition: LocalId(4),
                    then: Block(vec![
                        Statement::Loop(
                            asterion_mir::LabelId(0),
                            Block(vec![Statement::Let(
                                LocalId(5),
                                Value::Runtime(
                                    RuntimeFunction::ArrayTakeOwned,
                                    vec![LocalId(0), LocalId(2), LocalId(2)],
                                ),
                            )]),
                        ),
                        Statement::Let(LocalId(6), Value::Length(LocalId(0))),
                        Statement::Let(
                            LocalId(7),
                            compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(6)),
                        ),
                    ]),
                    otherwise: Block::default(),
                },
            ],
        );
        let safety = analyze(&function);
        assert_eq!(safety.of(LocalId(7)).known(), None);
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
        assert_eq!(safety.of(LocalId(5)).known(), Some(Truth::Holds));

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

    // [ARC-20]
    #[test]
    fn each_arm_of_a_match_in_one_long_block_is_looked_at_once() {
        // Each arm compares the first local with a number of its own. If each `Break` took back what all arms before
        // it found, this would take minutes, and end at the limit of time of a test.
        let count: u32 = 30_000;
        let mut arms = Vec::new();
        for arm in 0..count {
            let (number, is_equal) = (LocalId(2 + arm * 2), LocalId(3 + arm * 2));
            arms.push(Statement::Let(number, Value::Number(arm.into())));
            let compared = compare(Comparison::Equal, NumberType::I64, LocalId(0), number);
            arms.push(Statement::Let(is_equal, compared));
            arms.push(Statement::If {
                condition: is_equal,
                then: Block(vec![
                    Statement::Set(LocalId(1), number),
                    Statement::Break(label(0)),
                ]),
                otherwise: Block::default(),
            });
        }
        let last = LocalId(2 + count * 2);
        let body = vec![
            Statement::Declare(LocalId(1)),
            Statement::Labeled(label(0), Block(arms)),
            Statement::Let(
                last,
                compare(Comparison::Equal, NumberType::I64, LocalId(1), LocalId(1)),
            ),
        ];
        let locals = usize::try_from(last.0).unwrap() + 1;
        let safety = analyze(&function(locals, body));
        assert_eq!(safety.of(last).known(), Some(Truth::Holds));
    }

    // [EXP-42]
    #[test]
    fn what_is_known_about_a_value_outlives_the_local_that_nothing_names_any_more() {
        // `l3` is a copy of `l2`, which nothing names after that.
        let function = function(
            7,
            vec![
                Statement::Let(LocalId(1), Value::Number(9)),
                Statement::Let(LocalId(2), Value::Length(LocalId(0))),
                Statement::Let(LocalId(3), Value::Copy(LocalId(2))),
                Statement::Let(
                    LocalId(4),
                    compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(3)),
                ),
                Statement::If {
                    condition: LocalId(4),
                    then: Block(vec![
                        Statement::Let(LocalId(5), Value::Length(LocalId(0))),
                        Statement::Let(
                            LocalId(6),
                            compare(Comparison::Less, NumberType::Usize, LocalId(1), LocalId(5)),
                        ),
                    ]),
                    otherwise: Block::default(),
                },
            ],
        );
        let safety = analyze(&function);
        assert_eq!(safety.of(LocalId(6)).known(), Some(Truth::Holds));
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
        assert_eq!(safety.of(LocalId(3)).known(), Some(Truth::Holds));
    }

    // [TYP-43]
    #[test]
    fn a_stopped_block_forgets_the_call_it_zeroes() {
        let function = function(
            10,
            vec![
                Statement::Let(LocalId(2), Value::Number(0)),
                Statement::Let(
                    LocalId(3),
                    compare(Comparison::Greater, NumberType::I8, LocalId(0), LocalId(2)),
                ),
                Statement::If {
                    condition: LocalId(3),
                    then: Block(vec![
                        Statement::Let(LocalId(4), Value::Number(1)),
                        Statement::Let(
                            LocalId(5),
                            arithmetic(Operator::Add, NumberType::I8, LocalId(0), LocalId(4)),
                        ),
                        Statement::Stopped {
                            value: LocalId(6),
                            signal: LocalId(7),
                            then: Block(vec![Statement::Let(
                                LocalId(8),
                                compare(Comparison::Less, NumberType::I8, LocalId(5), LocalId(2)),
                            )]),
                        },
                        Statement::Let(
                            LocalId(9),
                            compare(Comparison::Less, NumberType::I8, LocalId(5), LocalId(2)),
                        ),
                    ]),
                    otherwise: Block::default(),
                },
            ],
        );
        let safety = analyze(&function);
        assert_eq!(safety.of(LocalId(8)).known(), None);
        assert_eq!(safety.of(LocalId(9)).known(), None);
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

    // [TYP-43]
    #[test]
    fn a_bound_that_does_not_keep_the_next_count_in_range_still_checks() {
        let [array, i, one, next, length, cond] = [0, 1, 2, 3, 4, 5].map(LocalId);
        let label = label(0);
        let body = Block(vec![
            Statement::Let(length, Value::Length(array)),
            Statement::Let(
                cond,
                compare(Comparison::LessOrEqual, NumberType::Usize, i, length),
            ),
            Statement::If {
                condition: cond,
                then: Block(vec![
                    Statement::Let(one, Value::Number(1)),
                    Statement::Let(next, arithmetic(Operator::Add, NumberType::Usize, i, one)),
                    Statement::Set(i, next),
                ]),
                otherwise: Block(vec![Statement::Break(label)]),
            },
        ]);
        let function = function(
            6,
            vec![
                Statement::Let(i, Value::Number(0)),
                Statement::Loop(label, body),
            ],
        );
        let safety = analyze(&function);
        assert!(!safety.of(next).overflow_safe());
    }

    // [TYP-43]
    #[test]
    fn a_step_larger_than_one_keeps_the_overflow_check_that_it_can_reach() {
        let [i, two, tmp, length, cond, next] = [0, 1, 2, 3, 4, 5].map(LocalId);
        let label = label(0);
        let body = Block(vec![
            Statement::Let(two, Value::Number(2)),
            Statement::Let(tmp, arithmetic(Operator::Add, NumberType::Usize, i, two)),
            Statement::Let(length, Value::Length(LocalId(7))),
            Statement::Let(
                cond,
                compare(Comparison::Less, NumberType::Usize, tmp, length),
            ),
            Statement::If {
                condition: cond,
                then: Block(vec![
                    Statement::Let(next, arithmetic(Operator::Add, NumberType::Usize, i, two)),
                    Statement::Set(i, next),
                ]),
                otherwise: Block(vec![Statement::Break(label)]),
            },
        ]);
        let function = function(
            8,
            vec![
                Statement::Let(i, Value::Number(0)),
                Statement::Loop(label, body),
            ],
        );
        let safety = analyze(&function);
        // After the step, `i` can be `usize.largest() - 1`, so `i + 2` goes around.
        assert!(!safety.of(tmp).overflow_safe());
        assert!(!safety.of(next).overflow_safe());
    }

    // [TYP-43]
    #[test]
    fn a_loop_bound_proves_the_next_count_and_its_index() {
        let [
            array,
            i,
            one_a,
            tmp,
            length,
            cond,
            one_b,
            again,
            bound,
            one_c,
            next,
            none,
        ] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].map(LocalId);
        let label = label(0);
        let body = Block(vec![
            Statement::Let(one_a, Value::Number(1)),
            Statement::Let(tmp, arithmetic(Operator::Add, NumberType::Usize, i, one_a)),
            Statement::Let(length, Value::Length(array)),
            Statement::Let(
                cond,
                compare(Comparison::Less, NumberType::Usize, tmp, length),
            ),
            Statement::If {
                condition: cond,
                then: Block(vec![
                    Statement::Let(one_b, Value::Number(1)),
                    Statement::Let(
                        again,
                        arithmetic(Operator::Add, NumberType::Usize, i, one_b),
                    ),
                    Statement::Let(
                        bound,
                        compare(Comparison::Less, NumberType::Usize, again, length),
                    ),
                    Statement::If {
                        condition: bound,
                        then: Block::default(),
                        otherwise: Block(vec![Statement::Let(
                            none,
                            Value::Runtime(RuntimeFunction::NoElement, vec![again, length]),
                        )]),
                    },
                    Statement::Let(one_c, Value::Number(1)),
                    Statement::Let(next, arithmetic(Operator::Add, NumberType::Usize, i, one_c)),
                    Statement::Set(i, next),
                ]),
                otherwise: Block(vec![Statement::Break(label)]),
            },
        ]);
        let function = function(
            12,
            vec![
                Statement::Let(i, Value::Number(0)),
                Statement::Loop(label, body),
            ],
        );
        let safety = analyze(&function);
        assert!(safety.of(tmp).overflow_safe());
        assert!(safety.of(again).overflow_safe());
        assert!(safety.of(next).overflow_safe());
        assert_eq!(safety.of(bound).known(), Some(Truth::Holds));
    }

    // [TYP-43]
    #[test]
    fn a_stop_that_leaves_the_block_changes_nothing_for_the_code_after_it() {
        let label = asterion_mir::LabelId(0);
        let again = |local: u32| {
            arithmetic(
                Operator::Remainder,
                NumberType::I64,
                LocalId(0),
                LocalId(local),
            )
        };
        let function = function(
            8,
            vec![
                Statement::Let(LocalId(2), Value::Number(2)),
                Statement::Labeled(
                    label,
                    Block(vec![
                        Statement::Let(LocalId(3), again(2)),
                        Statement::Stopped {
                            value: LocalId(4),
                            signal: LocalId(5),
                            then: Block(vec![Statement::Break(label)]),
                        },
                        Statement::Let(LocalId(6), again(2)),
                        Statement::Let(LocalId(7), again(1)),
                    ]),
                ),
            ],
        );
        let safety = analyze(&function);
        // The value itself is known to be right where the code goes on.
        assert!(safety.of(LocalId(3)).divisor_nonzero());
        assert!(safety.of(LocalId(6)).divisor_nonzero());
        assert!(!safety.of(LocalId(7)).divisor_nonzero());
    }
}
