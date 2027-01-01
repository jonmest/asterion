//! Lowers `match`, and the patterns of `let` and of parameters.

use asterion_abi::RuntimeFunction;
use asterion_core::{Arm, Body, Definition, ExprId, Literal, Pattern, PatternId, Ty, VariableId};

use crate::code::arrays;
use crate::code::function::{Lowering, Valued};
use crate::context::Layout;
use crate::problem::{Feature, Lowered, Problem};
use crate::types;
use asterion_mir::{Block, LabelId, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Value, ends};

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
            let message = this.context.text(ends::NO_ARM_FITS)?;
            let message = this.assign("message", Ty::String, Value::Static(message))?;
            this.emit(Statement::Panic(message.local, this.at));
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
                let local = if declared.is_mutable {
                    let ty = declared.ty.clone();
                    self.assign(&declared.name, ty, Value::Copy(value.local))?
                        .local
                } else {
                    value.local
                };
                self.bind_value(*variable, local)?;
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
                    local: value.local,
                    ty,
                };
                self.test_pattern(*inner, &inner_value, fail)
            }
            Pattern::Or(alternatives) => self.test_alternatives(alternatives, value, fail),
        }
    }

    /// Tests the fields of a record, a tuple-like record, or a variant.
    fn test_fields_pattern(
        &mut self,
        value: &Valued,
        variant: Option<&str>,
        fields: &[asterion_core::FieldPattern],
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let body = self.body;
        let layout = self.context.fields_of(&value.ty, variant)?;
        if self.context.flat_of(&value.ty, &self.scope)?.is_some() {
            return self.test_flat_fields(value, &layout, fields, fail);
        }
        if let (Some(fail), Some(_)) = (fail, variant) {
            let tag = self.assign(
                "tag",
                Ty::Integer(asterion_core::Integer::U16),
                Value::Tag(value.local),
            )?;
            self.test_word(tag.local, u64::from(layout.tag), fail)?;
        }
        for field in fields {
            if matches!(body.patterns[field.pattern], Pattern::Any) {
                continue;
            }
            let (position, ty) = layout.field(&field.name)?;
            let part = self.assign(&field.name, ty, Value::Field(value.local, position))?;
            self.test_pattern(field.pattern, &part, fail)?;
        }
        Ok(())
    }

    /// Tests the fields of a flat record, whose word is the field's value.
    fn test_flat_fields(
        &mut self,
        value: &Valued,
        layout: &Layout<'_>,
        fields: &[asterion_core::FieldPattern],
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let body = self.body;
        for field in fields {
            if matches!(body.patterns[field.pattern], Pattern::Any) {
                continue;
            }
            let (_, ty) = layout.field(&field.name)?;
            let part = Valued {
                local: value.local,
                ty,
            };
            self.test_pattern(field.pattern, &part, fail)?;
        }
        Ok(())
    }

    /// Gives the array of the elements from a position on to the variable of `..rest`.
    fn rest_of_array(
        &mut self,
        rest: Option<PatternId>,
        from: usize,
        value: &Valued,
    ) -> Lowered<()> {
        let Some(rest) = rest else {
            return Ok(());
        };
        // `..` alone wants nothing.
        let Pattern::Variable(variable, _) = &self.body.patterns[rest] else {
            return Ok(());
        };
        // An opaque type around the array looks as the array does.
        let ty = self.body.variables[*variable].ty.clone();
        let from = u64::try_from(from).map_err(|_| Problem::Broken("a large pattern"))?;
        let count = Ty::Integer(asterion_core::Integer::Usize);
        let from = self.number(count.clone(), from)?;
        let to = self.assign("length", count, Value::Length(value.local))?;
        let objects = self.holds_objects(&arrays::element_type(&value.ty)?)?;
        let slice = Value::Runtime(
            RuntimeFunction::ArraySliceOwned,
            vec![value.local, from.local, to.local, objects],
        );
        let rest_value = self.assign("rest", ty, slice)?;
        self.bind_pattern(rest, &rest_value)
    }

    fn test_tuple(
        &mut self,
        parts: &[PatternId],
        value: &Valued,
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        if value.ty == Ty::Never {
            // The code that gives the value never gets here, so its parts are never read.
            for part in parts {
                self.test_pattern(*part, value, fail)?;
            }
            return Ok(());
        }
        let types = match &value.ty {
            Ty::Tuple(types) => types.to_vec(),
            // A type that a bound fixes to a tuple: the pattern shows the types of the parts.
            Ty::Associated(_) => self.shown_types(parts)?,
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Parameter(_)
            | Ty::Named { .. }
            | Ty::Array(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => {
                return Err(Problem::Broken(
                    "a tuple pattern for a value that is not a tuple",
                ));
            }
        };
        for (position, (part, ty)) in parts.iter().zip(types.iter()).enumerate() {
            let position = u32::try_from(position).map_err(|_| Problem::Broken("a large tuple"))?;
            let element =
                self.assign("element", ty.clone(), Value::Field(value.local, position))?;
            self.test_pattern(*part, &element, fail)?;
        }
        Ok(())
    }

    /// The types of the parts of a tuple pattern, from the variables in it.
    fn shown_types(&self, parts: &[PatternId]) -> Lowered<Vec<Ty>> {
        let body = self.body;
        let mut found = Vec::new();
        for part in parts {
            found.push(match &body.patterns[*part] {
                Pattern::Any => Ty::Unit,
                Pattern::Variable(variable, _) => body.variables[*variable].ty.clone(),
                Pattern::Tuple(inner) => Ty::Tuple(self.shown_types(inner)?.into()),
                Pattern::Literal(_)
                | Pattern::Array { .. }
                | Pattern::Fields { .. }
                | Pattern::Wrapped(_)
                | Pattern::Or(_) => {
                    return Err(Problem::NotYet(Feature::AssociatedType));
                }
            });
        }
        Ok(found)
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
    fn test_word(&mut self, local: LocalId, expected: u64, fail: LabelId) -> Lowered<()> {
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
                let copy = self.assign(&name, ty, Value::Copy(local))?;
                self.bind_value(variable, copy.local)?;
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
        self.emit(Statement::Panic(message.local, self.at));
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
