//! Expressions and blocks.

use asterion_check::TyId;
use asterion_core::{Arm, BuiltIn, Effects, Expr, Float, Integer, Literal, Pattern, Step, Stopped};
use asterion_diag::ErrorReported;
use asterion_resolve::{ExprId, PatternId, Sign, Statement};
use asterion_span::NodeId;
use asterion_spec::library;

use crate::code::effects::answers::Ending;
use crate::code::effects::handlers::Operation;
use crate::code::lowering::Lowering;

/// For a bug in the compiler.
const NO_CURRENT: &str = "the value of a place was not read before its assignment";

impl Lowering<'_, '_> {
    pub(crate) fn expr(&mut self, id: ExprId) -> Result<asterion_core::ExprId, ErrorReported> {
        if let Some(position) = self.ends.iter().position(|ending| ending.of == id) {
            let Ending { end, .. } = self.ends.swap_remove(position);
            let points = self.points.len();
            let value = self.at_end(id, end)?;
            self.place(id, value);
            // Mostly, the code of `id` itself was noted already.
            let node = self.node(id);
            let is_noted = self
                .points
                .get(points..)
                .is_some_and(|new| new.contains(&node));
            return Ok(if is_noted {
                value
            } else {
                self.noted(id, value)
            });
        }
        if let Some(variable) = self.asked.get(&id) {
            return Ok(self.expressions.alloc(Expr::Variable(*variable)));
        }
        let expr = match self.code.checked.caught.get(&id).copied() {
            Some(failure) if !self.is_operation(id) => self.kept(id, failure)?,
            Some(_) | None => self.content(id)?,
        };
        let mut value = self.expressions.alloc(expr);
        self.place(id, value);
        if self.code.checked.alone.contains(&id) {
            let pattern = self.patterns.alloc(Pattern::Any);
            let steps = [Step { pattern, value }].into();
            let nothing = self.optional(None)?;
            value = self.expressions.alloc(Expr::Block {
                steps,
                value: nothing,
            });
        }
        let value = match self.code.checked.widened.get(&id).copied() {
            Some(wanted) => self.widen(id, value, wanted)?,
            None => value,
        };
        Ok(self.noted(id, value))
    }

    /// Remembers where an expression is, for warnings about the code that it becomes. The
    /// assignment or loop is the value of the block around it, if there are steps first.
    pub(crate) fn place(&mut self, id: ExprId, mut value: asterion_core::ExprId) {
        let node = self.node(id);
        self.places.insert(value, node);
        while let Expr::Block { value: inner, .. } = &self.expressions[value] {
            value = *inner;
            if self.places.get(&value).is_none() {
                self.places.insert(value, node);
            }
        }
    }

    pub(crate) fn content(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let content = &self.code.body.expressions[id].content;
        if let Some(content) = self.packed.get(&id) {
            return Ok(Expr::Literal(Literal::String(content.clone())));
        }
        if let asterion_resolve::Expr::Literal(literal) = content {
            if self.code.checked.functions.get(&id).is_some() {
                return self.generic_number(id, *literal, Sign::Plus);
            }
            let ty = self.code.checked.expressions.get(&id).copied();
            return self.literal(*literal, ty, node).map(Expr::Literal);
        }
        if let asterion_resolve::Expr::Text(parts) = content {
            return self.text(parts);
        }
        if let asterion_resolve::Expr::Display(value) = content {
            return self.display(id, *value);
        }
        if let asterion_resolve::Expr::Template {
            function,
            arguments,
        } = content
        {
            return self.call(id, *function, arguments);
        }
        if let asterion_resolve::Expr::Embedded(value) = content {
            return self.embedded(id, *value);
        }
        if let asterion_resolve::Expr::Local(local) = content {
            return self.known(*local, node).map(Expr::Variable);
        }
        if let asterion_resolve::Expr::Block { statements, value } = content {
            return self.block(statements, *value);
        }
        if let asterion_resolve::Expr::Call {
            function,
            arguments,
        } = content
        {
            return self.call(id, *function, arguments);
        }
        if let asterion_resolve::Expr::Binary {
            operator,
            left,
            right,
        } = content
        {
            return self.binary(id, *operator, *left, *right);
        }
        if let asterion_resolve::Expr::Unary { operator, operand } = content {
            return self.unary(id, *operator, *operand);
        }
        if let asterion_resolve::Expr::Match { value, arms } = content {
            return self.arms(*value, arms);
        }
        if let Some(control) = self.control(id)? {
            return Ok(control);
        }
        self.value_of(id)
    }

    /// Functions, method calls, and effects.
    fn value_of(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let content = &self.code.body.expressions[id].content;
        if let asterion_resolve::Expr::Const(value) = content {
            return Ok(Expr::Value(*value));
        }
        if let asterion_resolve::Expr::Function(_) | asterion_resolve::Expr::FunctionOf { .. } =
            content
        {
            return self.function(id);
        }
        if let asterion_resolve::Expr::MethodCall {
            receiver,
            arguments,
            ..
        } = content
        {
            return self.method_call(id, *receiver, arguments);
        }
        if let asterion_resolve::Expr::Closure(closure) = content {
            return self.closure(id, closure);
        }
        if let asterion_resolve::Expr::Operation { effect, name } = *content {
            return self.operation(Operation { id, effect, name });
        }
        if let asterion_resolve::Expr::Handle {
            value,
            clauses,
            on_return,
        } = content
        {
            return self.handle(id, *value, clauses, *on_return);
        }
        if let asterion_resolve::Expr::Question(value) = content {
            return self.question(id, *value);
        }
        self.data_of(id)
    }

    /// Records, variants, lists, and tuples.
    fn data_of(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let content = &self.code.body.expressions[id].content;
        if let asterion_resolve::Expr::Constructor(_) = content {
            return self.constructor(id);
        }
        if let asterion_resolve::Expr::Record { fields, .. } = content {
            return self.record(id, fields);
        }
        if let asterion_resolve::Expr::Update { base, fields } = content {
            return self.update(id, *base, fields);
        }
        if let asterion_resolve::Expr::Field { value, name } = content {
            return Ok(Expr::Field {
                value: self.expr(*value)?,
                name: self.code.project.text(*name),
            });
        }
        if let asterion_resolve::Expr::NamedField(named) = content {
            return self.named_field(id, named);
        }
        if let asterion_resolve::Expr::Element { value, position } = content {
            return self.element(*value, *position);
        }
        if let asterion_resolve::Expr::Index { value, position } = content {
            let arguments = vec![self.expr(*value)?, self.expr(*position)?];
            return Ok(Expr::BuiltIn {
                function: BuiltIn::ArrayElement,
                arguments: self.with_place(id, arguments),
                effects: Effects::none(),
            });
        }
        if let asterion_resolve::Expr::List { elements, rest } = content {
            return self.list(id, elements, *rest);
        }
        if let asterion_resolve::Expr::Tuple(parts) = content {
            if parts.is_empty() {
                return Ok(Expr::Literal(Literal::Unit));
            }
            let parts = parts.iter().map(|part| self.expr(*part));
            return parts.collect::<Result<_, _>>().map(Expr::Tuple);
        }
        let node = self.node(id);
        Err(self.broken(node, "this code should have been reported as not supported"))
    }

    // [EXP-46]
    fn if_let_else(
        &mut self,
        pattern: PatternId,
        value: asterion_core::ExprId,
        then: ExprId,
        otherwise: Option<ExprId>,
    ) -> Result<Expr, ErrorReported> {
        let fits = self.fitting(pattern, then)?;
        let otherwise = self.optional(otherwise)?;
        Ok(self.or_else(value, fits, otherwise))
    }

    /// The arm for the values that a pattern fits.
    pub(crate) fn fitting(
        &mut self,
        pattern: PatternId,
        then: ExprId,
    ) -> Result<Arm, ErrorReported> {
        Ok(Arm {
            pattern: self.pattern(pattern)?,
            condition: None,
            value: self.expr(then)?,
        })
    }

    /// Compares a value with a single pattern.
    pub(crate) fn or_else(
        &mut self,
        value: asterion_core::ExprId,
        fits: Arm,
        otherwise: asterion_core::ExprId,
    ) -> Expr {
        let others = Arm {
            pattern: self.patterns.alloc(Pattern::Any),
            condition: None,
            value: otherwise,
        };
        let arms = [fits, others].into();
        Expr::Match { value, arms }
    }

    fn arms(
        &mut self,
        value: ExprId,
        arms: &[asterion_resolve::Arm],
    ) -> Result<Expr, ErrorReported> {
        let value = self.expr(value)?;
        let mut lowered = Vec::new();
        for arm in arms {
            lowered.push(Arm {
                pattern: self.pattern(arm.pattern)?,
                condition: arm.guard.map(|guard| self.expr(guard)).transpose()?,
                value: self.expr(arm.value)?,
            });
        }
        let arms = lowered.into();
        Ok(Expr::Match { value, arms })
    }

    /// `if`, assignments, loops, and what leaves code. Returns `None` for everything else.
    fn control(&mut self, id: ExprId) -> Result<Option<Expr>, ErrorReported> {
        let content = &self.code.body.expressions[id].content;
        if let asterion_resolve::Expr::If {
            condition,
            then,
            otherwise,
        } = content
        {
            let condition = self.expr(*condition)?;
            let then = self.expr(*then)?;
            let otherwise = self.optional(*otherwise)?;
            return Ok(Some(self.choice(condition, then, otherwise)));
        }
        if let asterion_resolve::Expr::IfLet {
            pattern,
            value,
            then,
            otherwise,
        } = content
        {
            let value = self.expr(*value)?;
            return self
                .if_let_else(*pattern, value, *then, *otherwise)
                .map(Some);
        }
        if let asterion_resolve::Expr::Current(place) = content {
            let current = self.current.get(place).copied();
            let current = current.ok_or_else(|| self.broken(self.node(id), NO_CURRENT))?;
            return Ok(Some(self.expressions[current].clone()));
        }
        if let asterion_resolve::Expr::Assign { place, value } = *content {
            return self.assign(place, value).map(Some);
        }
        if let Some(repeated) = self.repeat(id)? {
            return Ok(Some(repeated));
        }
        self.jump(id)
    }

    /// The value of an expression, or `()` if there is none.
    pub(crate) fn optional(
        &mut self,
        id: Option<ExprId>,
    ) -> Result<asterion_core::ExprId, ErrorReported> {
        match id {
            Some(id) => self.expr(id),
            None => Ok(self.value(Literal::Unit)),
        }
    }

    pub(crate) fn literal(
        &mut self,
        literal: asterion_resolve::Literal,
        ty: Option<TyId>,
        node: NodeId,
    ) -> Result<Literal, ErrorReported> {
        match literal {
            asterion_resolve::Literal::Bool(value) => return Ok(Literal::Bool(value)),
            asterion_resolve::Literal::String(text) => {
                let text = self.code.project.text(text);
                return Ok(Literal::String(text));
            }
            asterion_resolve::Literal::Char(value) => return Ok(Literal::Char(value)),
            asterion_resolve::Literal::Integer { .. } | asterion_resolve::Literal::Float { .. } => {
            }
        }
        let ty = ty.and_then(|ty| self.code.translation().ty(ty));
        let digits = match literal {
            asterion_resolve::Literal::Float { digits, .. } => self.code.project.text(digits),
            asterion_resolve::Literal::Integer { value, .. } => {
                if let Some(asterion_core::Ty::Integer(ty)) = ty {
                    return Ok(Literal::Integer(value.into(), ty));
                }
                value.to_string()
            }
            asterion_resolve::Literal::Bool(_)
            | asterion_resolve::Literal::String(_)
            | asterion_resolve::Literal::Char(_) => String::new(),
        };
        // The exact value of an `f32` is also an `f64`.
        let value = match ty {
            Some(asterion_core::Ty::Float(Float::F32)) => digits.parse().map(f32::into),
            _ => digits.parse::<f64>(),
        };
        if let (Ok(value), Some(asterion_core::Ty::Float(ty))) = (value, ty) {
            return Ok(Literal::Float(format!("{value:?}"), ty));
        }
        Err(self.broken(
            node,
            "this value should have been reported as not supported",
        ))
    }

    /// A number of the type of a type parameter: a call of the function of a trait that gives it
    /// (TYP-85).
    pub(crate) fn generic_number(
        &mut self,
        id: ExprId,
        literal: asterion_resolve::Literal,
        sign: Sign,
    ) -> Result<Expr, ErrorReported> {
        let used = self.used_function(id)?;
        let is_float = self
            .code
            .context
            .function_in_prelude(library::FLOAT_LITERAL.of, library::FLOAT_LITERAL.name)
            == Some(used.function);
        let number = match literal {
            asterion_resolve::Literal::Integer { value, .. } if is_float => {
                Literal::Float(format!("{value}.0"), Float::F64)
            }
            asterion_resolve::Literal::Integer { value, .. } => {
                Literal::Integer(value.into(), Integer::U64)
            }
            asterion_resolve::Literal::Float { digits, .. } => {
                let value = self.code.project.text(digits).parse::<f64>();
                Literal::Float(format!("{:?}", value.unwrap_or_default()), Float::F64)
            }
            asterion_resolve::Literal::Bool(_)
            | asterion_resolve::Literal::String(_)
            | asterion_resolve::Literal::Char(_) => {
                return Err(self.broken(self.node(id), "this is not a number"));
            }
        };
        let number = match sign {
            Sign::Plus => number,
            Sign::Minus => negative(number),
        };
        Ok(Expr::Call {
            used,
            arguments: [self.value(number)].into(),
            effects: Effects::none(),
        })
    }

    fn block(
        &mut self,
        statements: &[Statement],
        value: Option<ExprId>,
    ) -> Result<Expr, ErrorReported> {
        let mut steps = Vec::new();
        let mut statements = statements.iter();
        let mut chosen = None;
        for statement in statements.by_ref() {
            if let Statement::Let {
                pattern,
                value: compared,
                otherwise: Some(otherwise),
                ..
            } = *statement
            {
                chosen = Some((pattern, compared, otherwise));
                break;
            }
            steps.push(self.statement(statement)?);
        }
        let value = match chosen {
            // [EXP-53]
            Some((pattern, compared, otherwise)) => {
                let compared = self.expr(compared)?;
                let pattern = self.pattern(pattern)?;
                let rest = self.block(statements.as_slice(), value)?;
                let fits = Arm {
                    pattern,
                    condition: None,
                    value: self.expressions.alloc(rest),
                };
                let otherwise = self.expr(otherwise)?;
                let choice = self.or_else(compared, fits, otherwise);
                self.expressions.alloc(choice)
            }
            None => match value {
                Some(value) if self.code.checked.dropped.contains(&value) => {
                    steps.push(self.statement(&Statement::Expression(value))?);
                    self.optional(None)?
                }
                _ => self.optional(value)?,
            },
        };
        let (last, value) = match self.steps_before_done(value) {
            Some((last, value)) => (last, value),
            None => (Box::default(), value),
        };
        steps.extend(last);
        if steps.is_empty() {
            return Ok(self.expressions[value].clone());
        }
        let steps = steps.into();
        Ok(Expr::Block { steps, value })
    }

    fn statement(&mut self, statement: &Statement) -> Result<Step, ErrorReported> {
        match statement {
            Statement::Let { pattern, value, .. } => {
                // The variables can only be used after this statement (EXP-06).
                let value = self.expr(*value)?;
                let pattern = self.pattern(*pattern)?;
                Ok(Step { pattern, value })
            }
            Statement::Expression(value) => Ok(Step {
                pattern: self.patterns.alloc(Pattern::Any),
                value: self.expr(*value)?,
            }),
            Statement::Defer(value) => {
                let value = self.expr(*value)?;
                Ok(Step {
                    pattern: self.patterns.alloc(Pattern::Any),
                    value: self.expressions.alloc(Expr::Defer {
                        value,
                        stopped: Stopped::Panic,
                    }),
                })
            }
        }
    }
}

/// The number with a `-` before it.
pub(crate) fn negative(literal: Literal) -> Literal {
    match literal {
        Literal::Integer(value, ty) => Literal::Integer(-value, ty),
        Literal::Float(digits, ty) => Literal::Float(format!("-{digits}"), ty),
        Literal::Char(_) | Literal::Bool(_) | Literal::String(_) | Literal::Unit => literal,
    }
}
