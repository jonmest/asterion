//! Expressions and blocks.

use asterion_check::TyId;
use asterion_core::{Arm, Expr, Literal, Pattern, Step};
use asterion_diag::ErrorReported;
use asterion_resolve::{ExprId, PatternId, Statement};
use asterion_span::NodeId;

use crate::code::effects::Operation;
use crate::code::lowering::Lowering;

impl Lowering<'_, '_> {
    pub(crate) fn expr(&mut self, id: ExprId) -> Result<asterion_core::ExprId, ErrorReported> {
        let expr = self.content(id)?;
        let value = self.expressions.alloc(expr);
        if let Some(wanted) = self.code.checked.widened.get(&id).copied() {
            return self.widen(id, value, wanted);
        }
        Ok(value)
    }

    fn content(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let content = &self.code.body.expressions[id].content;
        if let asterion_resolve::Expr::Literal(literal) = content {
            let ty = self.code.checked.expressions.get(&id).copied();
            return self.literal(*literal, ty, node).map(Expr::Literal);
        }
        if let asterion_resolve::Expr::Text(parts) = content {
            return self.text(parts);
        }
        if let asterion_resolve::Expr::Display(value) = content {
            return self.display(id, *value);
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
        if let asterion_resolve::Expr::If {
            condition,
            then,
            otherwise,
        } = content
        {
            let condition = self.expr(*condition)?;
            let then = self.expr(*then)?;
            let otherwise = self.optional(*otherwise)?;
            return Ok(self.choice(condition, then, otherwise));
        }
        if let asterion_resolve::Expr::IfLet {
            pattern,
            value,
            then,
            otherwise,
        } = content
        {
            return self.if_let(*pattern, *value, *then, *otherwise);
        }
        if let asterion_resolve::Expr::Match { value, arms } = content {
            return self.arms(*value, arms);
        }
        self.value_of(id)
    }

    /// Functions, method calls, and effects.
    fn value_of(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let content = &self.code.body.expressions[id].content;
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
            return self.operation(id, Operation { effect, name });
        }
        if let asterion_resolve::Expr::Handle {
            value,
            clauses,
            on_return,
        } = content
        {
            return self.handle(id, *value, clauses, *on_return);
        }
        if let asterion_resolve::Expr::Try(value) = content {
            return self.try_(id, *value);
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
        if let asterion_resolve::Expr::Element { value, position } = content {
            return self.element(*value, *position);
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
    fn if_let(
        &mut self,
        pattern: PatternId,
        value: ExprId,
        then: ExprId,
        otherwise: Option<ExprId>,
    ) -> Result<Expr, ErrorReported> {
        let value = self.expr(value)?;
        let fits = Arm {
            pattern: self.pattern(pattern)?,
            condition: None,
            value: self.expr(then)?,
        };
        let others = Arm {
            pattern: self.patterns.alloc(Pattern::Any),
            condition: None,
            value: self.optional(otherwise)?,
        };
        let arms = [fits, others].into();
        Ok(Expr::Match { value, arms })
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

    /// The value of an expression, or `()` if there is none.
    fn optional(&mut self, id: Option<ExprId>) -> Result<asterion_core::ExprId, ErrorReported> {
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
            asterion_resolve::Literal::Integer { value, .. } => {
                if let Some(asterion_core::Ty::Integer(ty)) =
                    ty.and_then(|ty| self.code.translation().ty(ty))
                {
                    return Ok(Literal::Integer(value.into(), ty));
                }
            }
            asterion_resolve::Literal::Float { .. } | asterion_resolve::Literal::Char(_) => {}
        }
        Err(self.broken(
            node,
            "this value should have been reported as not supported",
        ))
    }

    fn block(
        &mut self,
        statements: &[Statement],
        value: Option<ExprId>,
    ) -> Result<Expr, ErrorReported> {
        let mut steps = Vec::new();
        for statement in statements {
            steps.push(self.statement(statement)?);
        }
        let value = self.optional(value)?;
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
                    value: self.expressions.alloc(Expr::Defer(value)),
                })
            }
        }
    }
}
