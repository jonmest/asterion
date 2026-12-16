//! Expressions and blocks.

use asterion_core::{Expr, Literal, Step};
use asterion_diag::ErrorReported;
use asterion_resolve::{Argument, ExprId, ItemKind, Pattern, Statement};
use asterion_span::{ItemId, NodeId};

use crate::code::lowering;
use crate::code::lowering::Lowering;

impl Lowering<'_, '_> {
    pub(crate) fn expr(&mut self, id: ExprId) -> Result<asterion_core::ExprId, ErrorReported> {
        let expr = self.content(id)?;
        Ok(self.expressions.alloc(expr))
    }

    fn content(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let content = &self.code.body.expressions[id].content;
        if let asterion_resolve::Expr::Literal(literal) = content {
            return self.literal(*literal, id).map(Expr::Literal);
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
            return self.binary(*operator, *left, *right);
        }
        if let asterion_resolve::Expr::Unary { operator, operand } = content {
            return self.unary(*operator, *operand);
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
        if let asterion_resolve::Expr::Tuple(parts) = content
            && parts.is_empty()
        {
            return Ok(Expr::Literal(Literal::Unit));
        }
        Err(self.broken(node, "this code should have been reported as not supported"))
    }

    /// The value of an expression, or `()` if there is none.
    fn optional(&mut self, id: Option<ExprId>) -> Result<asterion_core::ExprId, ErrorReported> {
        match id {
            Some(id) => self.expr(id),
            None => Ok(self.value(Literal::Unit)),
        }
    }

    fn literal(
        &mut self,
        literal: asterion_resolve::Literal,
        id: ExprId,
    ) -> Result<Literal, ErrorReported> {
        match literal {
            asterion_resolve::Literal::Bool(value) => return Ok(Literal::Bool(value)),
            asterion_resolve::Literal::String(text) => {
                let text = self.code.project.text(text);
                return Ok(Literal::String(text));
            }
            asterion_resolve::Literal::Integer { value, .. } => {
                if let Some(asterion_check::Ty::Primitive(ty)) = self.code.ty(id)
                    && let Some(ty) = lowering::integer(*ty)
                {
                    return Ok(Literal::Integer(value.into(), ty));
                }
            }
            asterion_resolve::Literal::Float { .. } | asterion_resolve::Literal::Char(_) => {}
        }
        let node = self.node(id);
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
                // The variable can only be used after this statement (EXP-06).
                let value = self.expr(*value)?;
                let pattern = &self.code.body.patterns[*pattern];
                let variable = if let Pattern::Variable(local, None) = pattern.content {
                    Some(self.declare(local)?)
                } else {
                    None
                };
                let pattern = self.keep(variable);
                Ok(Step { pattern, value })
            }
            Statement::Expression(value) => Ok(Step {
                pattern: self.keep(None),
                value: self.expr(*value)?,
            }),
            Statement::Defer(value) => {
                let node = self.node(*value);
                Err(self.broken(node, "`defer` is in checked code"))
            }
        }
    }

    fn call(
        &mut self,
        id: ExprId,
        function: ExprId,
        arguments: &[Argument],
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(function);
        let asterion_resolve::Expr::Function(item) = self.code.body.expressions[function].content
        else {
            return Err(self.broken(node, "this is no function with a name"));
        };
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.expr(argument.value)?);
        }
        let positions = self.code.checked.arguments.get(&id);
        let positions = positions.ok_or_else(|| self.broken(node, "a call was not checked"))?;
        if positions.is_sorted() {
            return self.called(item, values, node);
        }
        // Arguments are evaluated in the order of the code, and not of the parameters (EXP-03).
        let mut steps = Vec::new();
        let mut sorted = Vec::new();
        for ((argument, value), position) in arguments.iter().zip(values).zip(positions) {
            let label = argument.label;
            let name = label.map(|label| self.code.project.text(label));
            let ty = self.code.ty(argument.value);
            let variable = self.variable(name.unwrap_or_default(), ty, argument.node)?;
            steps.push(Step {
                pattern: self.keep(Some(variable)),
                value,
            });
            sorted.push((*position, variable));
        }
        sorted.sort_by_key(|(position, _)| *position);
        let mut values = Vec::new();
        for (_, variable) in sorted {
            values.push(self.expressions.alloc(Expr::Variable(variable)));
        }
        let call = self.called(item, values, node)?;
        Ok(Expr::Block {
            steps: steps.into(),
            value: self.expressions.alloc(call),
        })
    }

    /// Calls a function, or does what a function that is built into the compiler does.
    fn called(
        &mut self,
        function: ItemId,
        arguments: Vec<asterion_core::ExprId>,
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        let project = self.code.project;
        let item = project.item(function);
        if item.is_none_or(|item| item.kind != ItemKind::ExternFunction) {
            let arguments = arguments.into();
            return Ok(Expr::Call {
                function,
                types: Box::default(),
                arguments,
            });
        }
        let name = project.text(function.name);
        if let ("stop", [message]) = (name.as_str(), &arguments[..]) {
            return Ok(Expr::Panic(*message));
        }
        Err(self.broken(node, "the compiler does not have this function"))
    }
}
