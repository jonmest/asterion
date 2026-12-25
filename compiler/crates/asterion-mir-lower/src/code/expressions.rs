//! Lowers expressions that compute values or steer control flow.

use std::mem;

use asterion_core::{Arithmetic, Comparison as CoreComparison, Expr, ExprId, Field, Literal};
use asterion_core::{Float, LoopId, Number, Step, Ty, VariableId};

use crate::code::function::{Lowering, Valued};
use crate::effects::{Exit, LeaveTarget, Target};
use crate::problem::{Lowered, Problem};
use crate::types;
use asterion_mir::Statement;
use asterion_mir::{Compared, Comparison, Operator, Value};

/// What happens at the end of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    Plain,
    /// Its deferred code runs, whose exit is the innermost one.
    RunsDeferred,
}

impl Lowering<'_, '_> {
    /// Lowers an expression, and gives back the local with its value. The locals that are made for
    /// it know its place.
    pub(crate) fn expression(&mut self, id: ExprId) -> Lowered<Valued> {
        self.at_code(id, |this| this.expression_here(id))
    }

    /// Lowers something that belongs to the place of an expression.
    pub(crate) fn at_code<T>(
        &mut self,
        id: ExprId,
        lower: impl FnOnce(&mut Self) -> Lowered<T>,
    ) -> Lowered<T> {
        let place = self.body.places.of_code(id);
        let site = place.map(|(place, listed)| self.context.site(place, listed));
        let site = site.transpose()?;
        let around = mem::replace(&mut self.at, site);
        let lowered = lower(self);
        self.at = around;
        lowered
    }

    fn expression_here(&mut self, id: ExprId) -> Lowered<Valued> {
        let body = self.body;
        match &body.expressions[id] {
            Expr::Literal(literal) => self.literal(literal),
            Expr::Variable(variable) => {
                let value = self.read(*variable)?;
                // There is no value of the type `Never`, so no code gets here.
                self.came_back(value)
            }
            Expr::Block { steps, value } => self.steps(steps, *value),
            Expr::Match { value, arms } => self.match_expression(*value, arms),
            Expr::Loop { id, body } => self.loop_expression(*id, *body),
            Expr::Assign { variable, value } => self.change(*variable, *value),
            Expr::Break(loop_id) => self.leave(Leaving::Break(*loop_id)),
            Expr::Continue(loop_id) => self.leave(Leaving::Continue(*loop_id)),
            Expr::Return(value) => self.leave(Leaving::Return(*value)),
            Expr::Panic(message) => self.leave(Leaving::Panic(*message)),
            Expr::Handle {
                handlers,
                value,
                on_return,
                result,
            } => self.handle_expression(handlers, *value, on_return.as_ref(), result),
            Expr::Resume(value) => self.resume(*value),
            Expr::Defer { .. } => Err(Problem::Broken("`defer` that is not a step of a block")),
            Expr::Try { handler, value } => self.try_expression(*handler, *value),
            Expr::List { ty, elements, rest } => self.list(ty, elements, *rest),
            Expr::Call { .. } | Expr::Apply { .. } | Expr::Closure { .. } => self.calling(id),
            Expr::Function(used) => self.function_value(used),
            Expr::Value(item) => self.global(*item),
            Expr::BuiltIn {
                function,
                arguments,
                effects,
            } => self.built_in_call(*function, arguments, effects),
            Expr::Perform { .. } => self.perform(id),
            Expr::Tuple(parts) => self.tuple(parts),
            Expr::Create {
                ty,
                variant,
                fields,
            } => self.create(ty, variant.as_deref(), fields),
            Expr::Array { ty, elements } => self.array(ty, elements),
            Expr::Wrap { ty, value } => self.wrap(ty, *value),
            Expr::Element { value, position } => self.element(*value, *position),
            Expr::Field { value, name } => self.field(*value, name),
            Expr::Arithmetic { .. } => self.arithmetic(id),
            Expr::Negate { ty, operand, place } => self.negate(*ty, *operand, place.as_deref()),
            Expr::Compare {
                operator,
                ty,
                left,
                right,
            } => self.compare(*operator, ty, *left, *right),
            Expr::Not(value) => self.not(*value),
            Expr::Text { ty, value } => self.text_of(ty, *value),
            Expr::Join(parts) => self.join(parts),
        }
    }

    /// Calls, and closures.
    fn calling(&mut self, id: ExprId) -> Lowered<Valued> {
        let body = self.body;
        let expression = &body.expressions[id];
        if let Expr::Call {
            used,
            arguments,
            effects,
        } = expression
        {
            if self.ends_round(id) {
                return self.start_round(used, arguments, effects);
            }
            return self.call(used, arguments, effects);
        }
        if let Expr::Apply {
            function,
            arguments,
            effects,
        } = expression
        {
            return self.apply(*function, arguments, effects);
        }
        if let Expr::Closure {
            parameters,
            effects,
            value,
        } = expression
        {
            return self.closure(parameters, effects, *value);
        }
        Err(Problem::Broken("a call that is not one"))
    }

    /// `break`, `continue`, `return`, and a panic, which never give a value.
    fn leave(&mut self, leaving: Leaving) -> Lowered<Valued> {
        let statement = match leaving {
            Leaving::Break(id) => {
                if let Some(token) = self.leaving_token(LeaveTarget::Break(id)) {
                    return self.leave_handle(token, None);
                }
                let label = self.loop_label(id);
                self.leave_deferred(Target::Loop(label))?;
                Statement::Break(label)
            }
            Leaving::Continue(id) => {
                if let Some(token) = self.leaving_token(LeaveTarget::Continue(id)) {
                    return self.leave_handle(token, None);
                }
                let label = self.loop_label(id);
                self.leave_deferred(Target::Loop(label))?;
                if let Some(block) = self.continue_block(id) {
                    Statement::Break(block)
                } else {
                    Statement::Continue(label)
                }
            }
            Leaving::Return(value) => {
                let value = self.expression(value)?.local;
                if let Some(token) = self.leaving_token(LeaveTarget::Return) {
                    return self.leave_handle(token, Some(value));
                }
                self.leave_deferred(Target::Function)?;
                Statement::Return(value)
            }
            Leaving::Panic(message) => Statement::Panic(self.expression(message)?.local),
        };
        self.emit(statement);
        self.never()
    }

    fn wrap(&mut self, ty: &Ty, value: ExprId) -> Lowered<Valued> {
        let value = self.expression(value)?;
        Ok(Valued {
            local: value.local,
            ty: ty.clone(),
        })
    }

    fn not(&mut self, value: ExprId) -> Lowered<Valued> {
        let value = self.expression(value)?;
        self.assign("not", Ty::Bool, Value::Not(value.local))
    }

    pub(crate) fn literal(&mut self, literal: &Literal) -> Lowered<Valued> {
        let (ty, bits) = match literal {
            Literal::Integer(value, integer) => (Ty::Integer(*integer), integer_bits(*value)?),
            Literal::Float(text, float) => (Ty::Float(*float), float_bits(text, *float)?),
            Literal::Char(character) => (Ty::Char, u64::from(u32::from(*character))),
            Literal::Bool(value) => (Ty::Bool, u64::from(*value)),
            Literal::Unit => return self.unit_value(),
            Literal::String(text) => {
                let text = self.context.text(text)?;
                return self.assign("text", Ty::String, Value::Static(text));
            }
        };
        self.number(ty, bits)
    }

    /// The value of a variable. A variable that can change is copied, so that the value stays
    /// the same when the variable changes later.
    pub(crate) fn read(&mut self, variable: VariableId) -> Lowered<Valued> {
        if let Some(place) = self.read_place(variable)? {
            return Ok(place);
        }
        let local = self.variable(variable)?;
        let declared = &self.body.variables[variable];
        let ty = declared.ty.clone();
        if self.is_cell(variable) {
            return self.assign(&declared.name, ty, Value::Field(local, 0));
        }
        if declared.is_mutable {
            return self.assign(&declared.name, ty, Value::Copy(local));
        }
        Ok(Valued { local, ty })
    }

    /// `{ let a = 1; a + 1 }`, whose deferred code runs after its value (EXP-34).
    fn steps(&mut self, steps: &[Step], value: ExprId) -> Lowered<Valued> {
        if let Some(counted) = self.known_loop(steps, value)? {
            return Ok(counted);
        }
        let body = self.body;
        let is_deferred = |step: &Step| matches!(body.expressions[step.value], Expr::Defer { .. });
        let has_deferred = steps.iter().any(is_deferred);
        if has_deferred {
            self.exits.push(Exit::Deferred(Vec::new()));
        }
        let end = if has_deferred {
            End::RunsDeferred
        } else {
            End::Plain
        };
        self.steps_from(steps, value, end)
    }

    /// The steps of a block from one on, and its value.
    pub(crate) fn steps_from(
        &mut self,
        steps: &[Step],
        value: ExprId,
        end: End,
    ) -> Lowered<Valued> {
        for (position, step) in steps.iter().enumerate() {
            if let Expr::Defer {
                value: code,
                stopped,
            } = self.body.expressions[step.value]
            {
                if self.context.answers_requests() {
                    let rest = steps.get(position + 1..).unwrap_or_default();
                    return self.defer_in_request(code, stopped, rest, value);
                }
                self.defer(code, stopped);
                continue;
            }
            if self.place_step(*step)? {
                continue;
            }
            let value = self.expression(step.value)?;
            self.at_code(step.value, |this| this.bind_pattern(step.pattern, &value))?;
        }
        let result = self.expression(value)?;
        let result = self.last_of_block(value, result)?;
        if end == End::RunsDeferred {
            self.end_deferred()?;
        }
        Ok(result)
    }

    /// `loop { ... }`
    fn loop_expression(&mut self, id: LoopId, body: ExprId) -> Lowered<Valued> {
        let label = self.loop_label(id);
        self.exits.push(Exit::Loop(label));
        let block = self.block(|this| this.expression(body));
        self.exits.pop();
        let (block, _) = block?;
        self.emit(Statement::Loop(label, block));
        // A loop that nothing leaves has no code after it.
        let mut all = self.body.expressions.iter();
        if all.any(|(_, expression)| *expression == Expr::Break(id)) {
            self.unit()
        } else {
            self.never()
        }
    }

    /// `x = value`
    fn change(&mut self, variable: VariableId, value: ExprId) -> Lowered<Valued> {
        let value = self.expression(value)?;
        let local = self.variable(variable)?;
        if self.is_cell(variable) {
            self.emit(Statement::SetField {
                object: local,
                field: 0,
                value: value.local,
            });
        } else {
            self.emit(Statement::Set(local, value.local));
        }
        self.unit()
    }

    fn arithmetic(&mut self, id: ExprId) -> Lowered<Valued> {
        let body = self.body;
        let Expr::Arithmetic {
            operator,
            ty: number,
            left,
            right,
            place,
        } = &body.expressions[id]
        else {
            return Err(Problem::Broken("arithmetic that is not"));
        };
        let (operator, number) = (*operator, *number);
        let left = self.expression(*left)?;
        let right = self.expression(*right)?;
        let place = place.as_deref();
        let place = place.map(|place| self.context.text(place)).transpose()?;
        let operator = match operator {
            Arithmetic::Add => Operator::Add,
            Arithmetic::Subtract => Operator::Subtract,
            Arithmetic::Multiply => Operator::Multiply,
            Arithmetic::Divide => Operator::Divide,
            Arithmetic::Remainder => Operator::Remainder,
        };
        let value = Value::Arithmetic {
            operator,
            number: types::number_type(number),
            left: left.local,
            right: right.local,
            place,
        };
        self.assign("result", number_ty(number), value)
    }

    fn negate(&mut self, number: Number, operand: ExprId, place: Option<&str>) -> Lowered<Valued> {
        let operand = self.expression(operand)?;
        let place = place.map(|place| self.context.text(place)).transpose()?;
        let value = Value::Negate {
            number: types::number_type(number),
            operand: operand.local,
            place,
        };
        self.assign("negated", number_ty(number), value)
    }

    fn compare(
        &mut self,
        operator: CoreComparison,
        ty: &Ty,
        left: ExprId,
        right: ExprId,
    ) -> Lowered<Valued> {
        let left = self.expression(left)?;
        let right = self.expression(right)?;
        let compared = match (ty, types::number_of(ty)) {
            (_, Some(number)) => Compared::Number(types::number_type(number)),
            (Ty::String, None) => Compared::Text,
            (_, None) => Compared::Word,
        };
        let operator = match operator {
            CoreComparison::Equal => Comparison::Equal,
            CoreComparison::NotEqual => Comparison::NotEqual,
            CoreComparison::Less => Comparison::Less,
            CoreComparison::LessOrEqual => Comparison::LessOrEqual,
            CoreComparison::Greater => Comparison::Greater,
            CoreComparison::GreaterOrEqual => Comparison::GreaterOrEqual,
        };
        let value = Value::Compare {
            operator,
            compared,
            left: left.local,
            right: right.local,
        };
        self.assign("compared", Ty::Bool, value)
    }

    /// `(a, b)`
    fn tuple(&mut self, parts: &[ExprId]) -> Lowered<Valued> {
        let mut locals = Vec::new();
        let mut types = Vec::new();
        for part in parts {
            let part = self.expression(*part)?;
            locals.push(part.local);
            types.push(part.ty);
        }
        let value = Value::New {
            tag: 0,
            fields: locals,
        };
        self.assign("tuple", Ty::Tuple(types.into()), value)
    }

    /// `Point { x: 1, y: 2 }` or `Circle(1)`. The fields are computed in the order of the code,
    /// and stored in the order of the declaration.
    fn create(&mut self, ty: &Ty, variant: Option<&str>, fields: &[Field]) -> Lowered<Valued> {
        let mut computed = Vec::new();
        for field in fields {
            computed.push((field.name.as_str(), self.expression(field.value)?.local));
        }
        let layout = self.context.fields_of(ty, variant)?;
        if layout.fields.is_empty() {
            let empty = self.context.empty_variant(layout.tag)?;
            return self.assign("variant", ty.clone(), Value::Static(empty));
        }
        let mut locals = Vec::new();
        for declared in layout.fields {
            let found = computed.iter().find(|(name, _)| *name == declared.name);
            let (_, local) = found.ok_or(Problem::Broken("a field has no value"))?;
            locals.push(*local);
        }
        let value = Value::New {
            tag: layout.tag,
            fields: locals,
        };
        self.assign("created", ty.clone(), value)
    }

    /// `[a, b]`
    fn array(&mut self, ty: &Ty, elements: &[ExprId]) -> Lowered<Valued> {
        let mut locals = Vec::new();
        for element in elements {
            locals.push(self.expression(*element)?.local);
        }
        self.assign("array", ty.clone(), Value::Array(locals))
    }

    /// `pair.0`
    fn element(&mut self, value: ExprId, position: usize) -> Lowered<Valued> {
        let value = self.expression(value)?;
        let Ty::Tuple(parts) = &value.ty else {
            return Err(Problem::Broken("an element of a value that is not a tuple"));
        };
        let ty = parts.get(position).cloned();
        let ty = ty.ok_or(Problem::Broken("a tuple has no such element"))?;
        let position = u32::try_from(position).map_err(|_| Problem::Broken("a large tuple"))?;
        self.assign("element", ty, Value::Field(value.local, position))
    }

    /// `point.x`
    fn field(&mut self, value: ExprId, name: &str) -> Lowered<Valued> {
        let value = self.expression(value)?;
        let layout = self.context.fields_of(&value.ty, None)?;
        let (position, ty) = layout.field(name)?;
        self.assign(name, ty, Value::Field(value.local, position))
    }
}

/// A way to leave code.
#[derive(Debug, Clone, Copy)]
enum Leaving {
    Break(LoopId),
    Continue(LoopId),
    Return(ExprId),
    Panic(ExprId),
}

/// The Core type of a type of numbers.
pub(crate) fn number_ty(number: Number) -> Ty {
    match number {
        Number::Integer(integer) => Ty::Integer(integer),
        Number::Float(float) => Ty::Float(float),
    }
}

/// The bits of a whole number, in two's complement.
fn integer_bits(value: i128) -> Lowered<u64> {
    if let Ok(value) = i64::try_from(value) {
        return Ok(value.cast_unsigned());
    }
    u64::try_from(value).map_err(|_| Problem::Broken("a whole number that does not fit 64 bits"))
}

/// The bits of a floating-point number. An `f32` has its bits in the lower half.
fn float_bits(text: &str, float: Float) -> Lowered<u64> {
    let text: String = text.chars().filter(|character| *character != '_').collect();
    let broken = |_| Problem::Broken("a floating-point number that cannot be read");
    match float {
        Float::F32 => Ok(u64::from(text.parse::<f32>().map_err(broken)?.to_bits())),
        Float::F64 => Ok(text.parse::<f64>().map_err(broken)?.to_bits()),
    }
}
