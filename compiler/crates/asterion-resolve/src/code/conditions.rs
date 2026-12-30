//! The parts of a condition, for the message of an assertion (MOD-23).

use crate::code::operators::{BinaryOperator, UnaryOperator};
use crate::code::tree::{Body, Expr, ExprId};

impl Body {
    /// The conditions that `&&` joins in this one, in the order of the code, or only this one.
    #[must_use]
    pub fn sides(&self, condition: ExprId) -> Vec<ExprId> {
        let mut sides = Vec::new();
        let mut left = vec![condition];
        while let Some(next) = left.pop() {
            if let Expr::Binary {
                operator: BinaryOperator::And,
                left: first,
                right,
            } = self.expressions[next].content
            {
                left.extend([right, first]);
            } else {
                sides.push(next);
            }
        }
        sides
    }

    /// The value that a condition such as `page.shows("tea")` or `!found.is_empty()` asks something.
    #[must_use]
    pub fn asked(&self, condition: ExprId) -> Option<ExprId> {
        let content = &self.expressions[condition].content;
        if let Expr::Unary {
            operator: UnaryOperator::Not,
            operand,
        } = content
        {
            return self.asked(*operand);
        }
        let Expr::MethodCall { receiver, .. } = content else {
            return None;
        };
        let is_written = matches!(self.expressions[*receiver].content, Expr::Literal(_));
        (!is_written).then_some(*receiver)
    }
}
