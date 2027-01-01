//! Lowers `match`, and the patterns of `let` and of parameters.

use asterion_core::{Arm, Body, Definition, ExprId, Literal, Pattern, PatternId, Ty, VariableId};

use crate::code::function::{Lowering, Valued};
use crate::control::dispatch::PrefixPlan;
use crate::problem::{Lowered, Problem};
use crate::types;
use asterion_mir::{Block, LabelId, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Value, ends};

impl Lowering<'_, '_> {
    /// `match value { ... }`: each arm is a block that the arm leaves when its pattern does not fit
    /// or its condition does not hold, and the whole match is a block that each arm leaves with its
    /// value.
    pub(crate) fn match_expression(&mut self, value: ExprId, arms: &[Arm]) -> Lowered<Valued> {
        let value = self.expression(value)?;
        let plan = self.plan_prefix(arms, &value.ty)?;
        let prefix = plan.as_ref().map_or(0, |plan| plan.length);
        let lowered = self.lower_match_arms(arms, &value, plan.as_ref(), prefix)?;
        let ty = match_result_type(&lowered);
        let flat = self.flat_words(&ty)?;
        let result = self.local_of("matched", &ty)?;
        self.emit(Statement::Declare(result));
        let other = match &flat {
            Some(_) => {
                let other = self.local_of("matched", &ty)?;
                self.emit(Statement::Declare(other));
                Some(other)
            }
            None => None,
        };
        let state = MatchState {
            result,
            other,
            end: self.label(),
        };
        self.emit_match_body(plan.as_ref(), &value, lowered, state)?;
        if let Some(key) = flat {
            let second = other.ok_or(Problem::Broken("a flat match without a second local"))?;
            return Ok(Valued::flat(result, second, key, ty));
        }
        Ok(Valued::one(result, ty))
    }

    /// Lowers the pattern and value of each arm before the match has its result locals.
    fn lower_match_arms(
        &mut self,
        arms: &[Arm],
        value: &Valued,
        plan: Option<&PrefixPlan>,
        prefix: usize,
    ) -> Lowered<Vec<LoweredArm>> {
        let mut lowered = Vec::new();
        for (position, arm) in arms.iter().enumerate() {
            let is_prefix = position < prefix;
            let next = if is_prefix {
                let plan = plan.ok_or(Problem::Broken("a prefix arm without a plan"))?;
                plan.fallback
            } else {
                self.label()
            };
            let (block, result) = self.block(|this| {
                if is_prefix {
                    let plan = plan.ok_or(Problem::Broken("a prefix arm without a plan"))?;
                    this.test_after_dispatch(arm.pattern, value, plan, next)?;
                } else {
                    this.test_pattern(arm.pattern, value, Some(next))?;
                }
                if let Some(condition) = arm.condition {
                    let condition = this.expression(condition)?;
                    this.leave_unless(condition.local()?, next);
                }
                this.expression(arm.value)
            })?;
            lowered.push(LoweredArm {
                next: (!is_prefix).then_some(next),
                block,
                result,
            });
        }
        Ok(lowered)
    }

    /// Emits the decision tree for the prefix and the arms that follow it.
    fn emit_match_body(
        &mut self,
        plan: Option<&PrefixPlan>,
        value: &Valued,
        lowered: Vec<LoweredArm>,
        state: MatchState,
    ) -> Lowered<()> {
        let prefix = plan.map_or(0, |plan| plan.length);
        let mut all_arms = lowered.into_iter();
        let prefix_arms: Vec<LoweredArm> = all_arms.by_ref().take(prefix).collect();
        let suffix_arms: Vec<LoweredArm> = all_arms.collect();
        let (all, ()) = self.block(|this| {
            if let Some(plan) = plan {
                let mut targets = Vec::with_capacity(prefix_arms.len());
                for arm in prefix_arms {
                    targets.push(arm_finish(arm, state.result, state.other, state.end)?);
                }
                this.emit_dispatch(plan, value, targets)?;
            }
            for arm in suffix_arms {
                let next = arm
                    .next
                    .ok_or(Problem::Broken("a suffix arm without a label"))?;
                let block = arm_finish(arm, state.result, state.other, state.end)?;
                this.emit(Statement::Labeled(next, block));
            }
            let message = this.context.text(ends::NO_ARM_FITS)?;
            let message = this.assign("message", Ty::String, Value::Static(message))?;
            let local = message.local()?;
            this.emit(Statement::Panic(local, this.at));
            Ok(())
        })?;
        self.emit(Statement::Labeled(state.end, all));
        Ok(())
    }

    /// Gives the variables of a pattern that always fits their values.
    pub(crate) fn bind_pattern(&mut self, pattern: PatternId, value: &Valued) -> Lowered<()> {
        self.test_pattern(pattern, value, None)
    }

    /// Leaves the block with the label `fail` if the pattern does not fit the value, and gives its
    /// variables their values. Without a label, the pattern always fits, and nothing is tested.
    pub(crate) fn test_pattern(
        &mut self,
        pattern: PatternId,
        value: &Valued,
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let body = self.body;
        match &body.patterns[pattern] {
            Pattern::Any => Ok(()),
            Pattern::Variable(variable, inner) => {
                let declared = &body.variables[*variable];
                let bound = if declared.is_mutable {
                    let name = declared.name.clone();
                    self.copy_value(&name, value)?
                } else {
                    Valued {
                        words: value.words.clone(),
                        ty: declared.ty.clone(),
                    }
                };
                self.bind_value(*variable, &bound)?;
                match inner {
                    Some(inner) => self.test_pattern(*inner, value, fail),
                    None => Ok(()),
                }
            }
            Pattern::Literal(literal) => self.test_literal(literal, value, fail),
            Pattern::Tuple(parts) => self.test_tuple(parts, value, fail),
            Pattern::Array {
                elements,
                length,
                rest,
            } => {
                self.test_array(elements, *length, value, fail)?;
                self.rest_of_array(*rest, elements.len(), value)
            }
            Pattern::Fields { variant, fields } => {
                self.test_fields_pattern(value, variant.as_deref(), fields, fail)
            }
            Pattern::Wrapped(inner) => {
                let ty = self.unwrapped(&value.ty)?;
                let inner_value = Valued {
                    words: value.words.clone(),
                    ty,
                };
                self.test_pattern(*inner, &inner_value, fail)
            }
            Pattern::Or(alternatives) => self.test_alternatives(alternatives, value, fail),
        }
    }

    fn test_literal(
        &mut self,
        literal: &Literal,
        value: &Valued,
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let Some(fail) = fail else {
            return Ok(());
        };
        let expected = self.literal(literal)?;
        let compared = match (&value.ty, types::number_of(&value.ty)) {
            (_, Some(number)) => Compared::Number(types::number_type(number)),
            (Ty::String, None) => Compared::Text,
            (_, None) => Compared::Word,
        };
        let comparison = Value::Compare {
            operator: Comparison::Equal,
            compared,
            left: value.local()?,
            right: expected.local()?,
        };
        let fits = self.assign("fits", Ty::Bool, comparison)?;
        self.leave_unless(fits.local()?, fail);
        Ok(())
    }

    /// Leaves the block `fail` unless the word in `local` is `expected`.
    pub(crate) fn test_word(
        &mut self,
        local: LocalId,
        expected: u64,
        fail: LabelId,
    ) -> Lowered<()> {
        let expected = self.number(Ty::Integer(asterion_core::Integer::U16), expected)?;
        let comparison = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Word,
            left: local,
            right: expected.local()?,
        };
        let fits = self.assign("fits", Ty::Bool, comparison)?;
        self.leave_unless(fits.local()?, fail);
        Ok(())
    }

    /// `A | B`: the pattern fits if one of the alternatives does. All of them have the same
    /// variables: these are declared before the test, and the alternative that fits sets them.
    fn test_alternatives(
        &mut self,
        alternatives: &[PatternId],
        value: &Valued,
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let named = alternatives
            .iter()
            .any(|alternative| self.names_values(*alternative));
        if !named && fail.is_none() {
            return Ok(());
        }
        let mut variables = Vec::new();
        if let Some(first) = alternatives.first() {
            pattern_variables(self.body, *first, &mut variables);
        }
        let mut shared = Vec::new();
        for variable in variables {
            let declared = &self.body.variables[variable];
            let (name, ty) = (declared.name.clone(), declared.ty.clone());
            let local = self.local_of(&name, &ty)?;
            self.emit(Statement::Declare(local));
            shared.push((variable, local));
        }
        self.try_alternatives(alternatives, value, fail, &shared)?;
        for (variable, local) in shared {
            let declared = &self.body.variables[variable];
            if declared.is_mutable {
                // A declared local is set once, so a variable that changes gets a copy.
                let ty = declared.ty.clone();
                let name = declared.name.clone();
                let value = self.valued_one(local, ty)?;
                let copy = self.copy_value(&name, &value)?;
                self.bind_value(variable, &copy)?;
            } else {
                self.bind(variable, local);
            }
        }
        Ok(())
    }

    /// Tries the alternatives in order, and leaves the block `fail` if none fits. Without a label
    /// the checker has shown that one fits. The alternative that fits gives its values to the
    /// declared locals only after all its tests passed, so that each is set once.
    fn try_alternatives(
        &mut self,
        alternatives: &[PatternId],
        value: &Valued,
        fail: Option<LabelId>,
        shared: &[(VariableId, LocalId)],
    ) -> Lowered<()> {
        let fits = self.label();
        let (block, ()) = self.block(|this| {
            for alternative in alternatives {
                let next = this.label();
                let (tried, ()) = this.block(|this| {
                    this.test_pattern(*alternative, value, Some(next))?;
                    this.give_values(shared)?;
                    this.emit(Statement::Break(fits));
                    Ok(())
                })?;
                this.emit(Statement::Labeled(next, tried));
            }
            this.leave_or_panic(fail)
        })?;
        self.emit(Statement::Labeled(fits, block));
        Ok(())
    }

    /// Gives the declared locals the values of the variables that an alternative bound.
    fn give_values(&mut self, shared: &[(VariableId, LocalId)]) -> Lowered<()> {
        for (variable, local) in shared {
            let own = self.variable(*variable)?;
            self.emit(Statement::Set(*local, own));
        }
        Ok(())
    }

    /// Leaves the block `fail`, or stops the program if there is none.
    fn leave_or_panic(&mut self, fail: Option<LabelId>) -> Lowered<()> {
        if let Some(fail) = fail {
            self.emit(Statement::Break(fail));
            return Ok(());
        }
        let message = self
            .context
            .text("no alternative of a pattern matches the value")?;
        let message = self.assign("message", Ty::String, Value::Static(message))?;
        self.emit(Statement::Panic(message.local()?, self.at));
        Ok(())
    }

    /// Whether a pattern gives a value a name.
    fn names_values(&self, pattern: PatternId) -> bool {
        match &self.body.patterns[pattern] {
            Pattern::Variable(..) => true,
            Pattern::Any | Pattern::Literal(_) => false,
            Pattern::Tuple(parts) | Pattern::Or(parts) => {
                parts.iter().any(|part| self.names_values(*part))
            }
            Pattern::Array { elements, rest, .. } => {
                let mut parts = elements.iter().chain(rest);
                parts.any(|part| self.names_values(*part))
            }
            Pattern::Fields { fields, .. } => {
                fields.iter().any(|field| self.names_values(field.pattern))
            }
            Pattern::Wrapped(inner) => self.names_values(*inner),
        }
    }

    /// Leaves the block with the label unless the condition is 1.
    pub(crate) fn leave_unless(&mut self, condition: LocalId, label: LabelId) {
        self.emit(Statement::If {
            condition,
            then: Block::default(),
            otherwise: Block(vec![Statement::Break(label)]),
        });
    }

    /// The type that an `opaque` type wraps.
    pub(super) fn unwrapped(&self, ty: &Ty) -> Lowered<Ty> {
        let Ty::Named { id, arguments, .. } = ty else {
            return Ok(ty.clone());
        };
        let declaration = self.context.declaration(*id)?;
        match &declaration.definition {
            Definition::Wrapper(inner) => {
                self.context
                    .declared(inner, &declaration.type_parameters, arguments)
            }
            Definition::Record(_) | Definition::Sum(_) => Ok(ty.clone()),
        }
    }
}

/// Where a match gives its result and where its arms leave it.
#[derive(Clone, Copy)]
struct MatchState {
    /// The first result local.
    result: LocalId,
    /// The second result local of a flat value of two words.
    other: Option<LocalId>,
    /// The label of the block that the arms leave when they give a result.
    end: LabelId,
}

/// The type of the value of a match, which is the first arm's type that is not `Never`.
fn match_result_type(lowered: &[LoweredArm]) -> Ty {
    lowered
        .iter()
        .map(|arm| &arm.result.ty)
        .find(|ty| **ty != Ty::Never)
        .cloned()
        .unwrap_or(Ty::Never)
}

/// An arm while its pattern and value are lowered, before the match has its result locals.
struct LoweredArm {
    /// Its label for a suffix arm; a prefix arm leaves for the fallback of its plan instead.
    next: Option<LabelId>,
    /// Its code.
    block: Block,
    /// Its value.
    result: Valued,
}

/// Gives an arm's value to the result locals and leaves the match with the label `end`.
fn arm_finish(
    arm: LoweredArm,
    result: LocalId,
    other: Option<LocalId>,
    end: LabelId,
) -> Lowered<Block> {
    let mut statements = arm.block.0;
    statements.extend(arm_sets(&arm.result, result, other)?);
    statements.push(Statement::Break(end));
    Ok(Block(statements))
}

/// The statements that give a match arm's value to the result locals.
fn arm_sets(arm: &Valued, result: LocalId, other: Option<LocalId>) -> Lowered<Vec<Statement>> {
    if arm.ty == Ty::Never {
        return Ok(Vec::new());
    }
    let mut sets = vec![Statement::Set(result, arm.words.first)];
    if let Some(other) = other {
        let second = arm
            .words
            .second
            .ok_or(Problem::Broken("a flat value with one word"))?;
        sets.push(Statement::Set(other, second));
    }
    Ok(sets)
}

/// The variables that a pattern gives values to.
pub(crate) fn pattern_variables(body: &Body, pattern: PatternId, found: &mut Vec<VariableId>) {
    match &body.patterns[pattern] {
        Pattern::Variable(variable, inner) => {
            found.push(*variable);
            if let Some(inner) = inner {
                pattern_variables(body, *inner, found);
            }
        }
        Pattern::Any | Pattern::Literal(_) => {}
        Pattern::Tuple(parts) => {
            for part in parts {
                pattern_variables(body, *part, found);
            }
        }
        Pattern::Or(parts) => {
            if let Some(first) = parts.first() {
                pattern_variables(body, *first, found);
            }
        }
        Pattern::Array { elements, rest, .. } => {
            for part in elements.iter().chain(rest) {
                pattern_variables(body, *part, found);
            }
        }
        Pattern::Fields { fields, .. } => {
            for field in fields {
                pattern_variables(body, field.pattern, found);
            }
        }
        Pattern::Wrapped(inner) => pattern_variables(body, *inner, found),
    }
}
