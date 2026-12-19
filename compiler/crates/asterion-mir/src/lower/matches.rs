//! Lowers `match`, and the patterns of `let` and of parameters.

use asterion_core::{Arm, Definition, ExprId, Literal, Pattern, PatternId, Ty};

use crate::lower::function::{Lowering, Valued};
use crate::lower::types;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Block, Compared, Comparison, LabelId, Statement, Value};

impl Lowering<'_, '_> {
    /// `match value { ... }`: each arm is a block that the arm leaves when its pattern does not fit
    /// or its condition does not hold, and the whole match is a block that each arm leaves with its
    /// value.
    pub(crate) fn match_expression(&mut self, value: ExprId, arms: &[Arm]) -> Lowered<Valued> {
        let value = self.expression(value)?;
        let mut lowered = Vec::new();
        for arm in arms {
            let next = self.label();
            let (block, result) = self.block(|this| {
                this.test_pattern(arm.pattern, &value, Some(next))?;
                if let Some(condition) = arm.condition {
                    let condition = this.expression(condition)?;
                    this.leave_unless(condition.local, next);
                }
                this.expression(arm.value)
            })?;
            lowered.push((next, block, result));
        }
        let mut ty = lowered.iter().map(|(_, _, result)| &result.ty);
        let ty = ty
            .find(|ty| **ty != Ty::Never)
            .cloned()
            .unwrap_or(Ty::Never);
        let result = self.local_of("matched", &ty)?;
        self.emit(Statement::Declare(result));
        let end = self.label();
        let (all, ()) = self.block(|this| {
            for (next, Block(mut statements), arm) in lowered {
                if arm.ty != Ty::Never {
                    statements.push(Statement::Set(result, arm.local));
                }
                statements.push(Statement::Break(end));
                this.emit(Statement::Labeled(next, Block(statements)));
            }
            let message = this.context.text("no arm of a match fits")?;
            let message = this.assign("message", Ty::String, Value::Static(message))?;
            this.emit(Statement::Panic(message.local));
            Ok(())
        })?;
        self.emit(Statement::Labeled(end, all));
        Ok(Valued { local: result, ty })
    }

    /// Gives the variables of a pattern that always fits their values.
    pub(crate) fn bind_pattern(&mut self, pattern: PatternId, value: &Valued) -> Lowered<()> {
        self.test_pattern(pattern, value, None)
    }

    /// Leaves the block with the label `fail` if the pattern does not fit the value, and gives its
    /// variables their values. Without a label, the pattern always fits, and nothing is tested.
    fn test_pattern(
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
                let local = if declared.is_mutable {
                    let ty = declared.ty.clone();
                    self.assign(&declared.name, ty, Value::Copy(value.local))?
                        .local
                } else {
                    value.local
                };
                self.bind(*variable, local);
                match inner {
                    Some(inner) => self.test_pattern(*inner, value, fail),
                    None => Ok(()),
                }
            }
            Pattern::Literal(literal) => self.test_literal(literal, value, fail),
            Pattern::Tuple(parts) => self.test_tuple(parts, value, fail),
            Pattern::Array { .. } => Err(Problem::NotYet(Feature::ArrayPattern)),
            Pattern::Fields { variant, fields } => {
                let layout = self.context.fields_of(&value.ty, variant.as_deref())?;
                if let (Some(fail), Some(_)) = (fail, variant) {
                    let tag = self.assign(
                        "tag",
                        Ty::Integer(asterion_core::Integer::U16),
                        Value::Tag(value.local),
                    )?;
                    self.test_word(tag.local, u64::from(layout.tag), fail)?;
                }
                for field in fields {
                    let (position, ty) = layout.field(&field.name)?;
                    let part = self.assign(&field.name, ty, Value::Field(value.local, position))?;
                    self.test_pattern(field.pattern, &part, fail)?;
                }
                Ok(())
            }
            Pattern::Wrapped(inner) => {
                let ty = self.unwrapped(&value.ty)?;
                let inner_value = Valued {
                    local: value.local,
                    ty,
                };
                self.test_pattern(*inner, &inner_value, fail)
            }
            Pattern::Or(alternatives) => self.test_alternatives(alternatives, value, fail),
        }
    }

    fn test_tuple(
        &mut self,
        parts: &[PatternId],
        value: &Valued,
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let Ty::Tuple(types) = &value.ty else {
            return Err(Problem::Broken(
                "a tuple pattern for a value that is not a tuple",
            ));
        };
        for (position, (part, ty)) in parts.iter().zip(types.iter()).enumerate() {
            let position = u32::try_from(position).map_err(|_| Problem::Broken("a large tuple"))?;
            let element =
                self.assign("element", ty.clone(), Value::Field(value.local, position))?;
            self.test_pattern(*part, &element, fail)?;
        }
        Ok(())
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
            left: value.local,
            right: expected.local,
        };
        let fits = self.assign("fits", Ty::Bool, comparison)?;
        self.leave_unless(fits.local, fail);
        Ok(())
    }

    /// Leaves the block `fail` unless the word in `local` is `expected`.
    fn test_word(
        &mut self,
        local: crate::tree::LocalId,
        expected: u64,
        fail: LabelId,
    ) -> Lowered<()> {
        let expected = self.number(Ty::Integer(asterion_core::Integer::U16), expected)?;
        let comparison = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Word,
            left: local,
            right: expected.local,
        };
        let fits = self.assign("fits", Ty::Bool, comparison)?;
        self.leave_unless(fits.local, fail);
        Ok(())
    }

    /// `A | B`, whose alternatives name no values: the pattern fits if one of them does.
    fn test_alternatives(
        &mut self,
        alternatives: &[PatternId],
        value: &Valued,
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let Some(fail) = fail else {
            return Ok(());
        };
        if alternatives
            .iter()
            .any(|alternative| self.names_values(*alternative))
        {
            return Err(Problem::NotYet(Feature::NamesInAlternatives));
        }
        let fits = self.label();
        let (block, ()) = self.block(|this| {
            for alternative in alternatives {
                let next = this.label();
                let (tried, ()) = this.block(|this| {
                    this.test_pattern(*alternative, value, Some(next))?;
                    this.emit(Statement::Break(fits));
                    Ok(())
                })?;
                this.emit(Statement::Labeled(next, tried));
            }
            this.emit(Statement::Break(fail));
            Ok(())
        })?;
        self.emit(Statement::Labeled(fits, block));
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
            Pattern::Array { elements, .. } => elements.iter().any(|part| self.names_values(*part)),
            Pattern::Fields { fields, .. } => {
                fields.iter().any(|field| self.names_values(field.pattern))
            }
            Pattern::Wrapped(inner) => self.names_values(*inner),
        }
    }

    /// Leaves the block with the label unless the condition is 1.
    pub(crate) fn leave_unless(&mut self, condition: crate::tree::LocalId, label: LabelId) {
        self.emit(Statement::If {
            condition,
            then: Block::default(),
            otherwise: Block(vec![Statement::Break(label)]),
        });
    }

    /// The type that an `opaque` type wraps.
    fn unwrapped(&self, ty: &Ty) -> Lowered<Ty> {
        let Ty::Named { id, arguments, .. } = ty else {
            return Ok(ty.clone());
        };
        let declaration = self.context.declaration(*id)?;
        match &declaration.definition {
            Definition::Wrapper(inner) => Ok(types::substitute(
                inner,
                &declaration.type_parameters,
                arguments,
            )),
            Definition::Record(_) | Definition::Sum(_) => Ok(ty.clone()),
        }
    }
}
