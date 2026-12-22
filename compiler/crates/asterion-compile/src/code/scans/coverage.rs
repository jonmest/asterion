//! Where code notes that the program came to it (CMD-03): each statement, the value of each block,
//! and each piece of code that runs or does not run depending on something, such as an arm of a
//! `match`. A line is reached if one of its pieces is.

use std::iter;

use asterion_core::{BuiltIn, Effects, Integer, Literal, Pattern, Step};
use asterion_resolve::{Body, Expr, ExprId, Statement};
use asterion_span::UnorderedSet;

use crate::code::lowering::Lowering;

/// The pieces of the code of a declaration. A block is none, because its statements are.
pub(crate) fn pieces(body: &Body) -> UnorderedSet<ExprId> {
    let inside = body.expressions.iter();
    let inside = inside.flat_map(|(_, expression)| directly_in(&expression.content));
    let mut pieces = UnorderedSet::default();
    for piece in iter::once(body.value).chain(inside) {
        if !matches!(body.expressions[piece].content, Expr::Block { .. }) {
            pieces.insert(piece);
        }
    }
    pieces
}

/// The code directly in an expression that runs on its own.
fn directly_in(expression: &Expr) -> Vec<ExprId> {
    match expression {
        Expr::Block { statements, value } => statements
            .iter()
            .flat_map(of_statement)
            .chain(*value)
            .collect(),
        Expr::If {
            then, otherwise, ..
        }
        | Expr::IfLet {
            then, otherwise, ..
        } => [Some(*then), *otherwise].into_iter().flatten().collect(),
        Expr::Match { arms, .. } => arms.iter().map(|arm| arm.value).collect(),
        Expr::Handle {
            value,
            clauses,
            on_return,
        } => {
            let clauses = clauses.iter().map(|clause| clause.value);
            let on_return = on_return.map(|clause| clause.value);
            iter::once(*value).chain(clauses).chain(on_return).collect()
        }
        Expr::For { body, .. } | Expr::While { body, .. } | Expr::WhileLet { body, .. } => {
            vec![*body]
        }
        Expr::Closure(closure) => vec![closure.value],
        Expr::Error(_)
        | Expr::Literal(_)
        | Expr::Text(_)
        | Expr::Display(_)
        | Expr::Template { .. }
        | Expr::Embedded(_)
        | Expr::Local(_)
        | Expr::Current(_)
        | Expr::Function(_)
        | Expr::Const(_)
        | Expr::Constructor(_)
        | Expr::Operation { .. }
        | Expr::FunctionOf { .. }
        | Expr::Resume
        | Expr::Hole(_)
        | Expr::Tuple(_)
        | Expr::List { .. }
        | Expr::Record { .. }
        | Expr::Update { .. }
        | Expr::Return(_)
        | Expr::Break
        | Expr::Continue
        | Expr::Binary { .. }
        | Expr::Unary { .. }
        | Expr::Field { .. }
        | Expr::Element { .. }
        | Expr::Call { .. }
        | Expr::MethodCall { .. }
        | Expr::Index { .. }
        | Expr::Try(_)
        | Expr::Question(_)
        | Expr::Assign { .. } => Vec::new(),
    }
}

/// The code of a statement.
fn of_statement(statement: &Statement) -> Vec<ExprId> {
    match statement {
        Statement::Let {
            value, otherwise, ..
        } => [Some(*value), *otherwise].into_iter().flatten().collect(),
        Statement::Defer(value) | Statement::Expression(value) => vec![*value],
    }
}

impl Lowering<'_, '_> {
    /// `value`, after a note that the program came to it, if it is a piece of code that is covered.
    pub(crate) fn noted(
        &mut self,
        id: ExprId,
        value: asterion_core::ExprId,
    ) -> asterion_core::ExprId {
        let Some(first) = self.code.first_point.filter(|_| self.pieces.contains(&id)) else {
            return value;
        };
        let number = i128::try_from(first + self.points.len()).unwrap_or_default();
        self.points.push(self.node(id));
        let number = self.value(Literal::Integer(number, Integer::I64));
        let note = self.expressions.alloc(asterion_core::Expr::BuiltIn {
            function: BuiltIn::Reached,
            arguments: [number].into(),
            effects: Effects::none(),
        });
        let step = Step {
            pattern: self.patterns.alloc(Pattern::Any),
            value: note,
        };
        self.expressions.alloc(asterion_core::Expr::Block {
            steps: [step].into(),
            value,
        })
    }
}
