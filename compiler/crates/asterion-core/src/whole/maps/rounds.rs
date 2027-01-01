//! The parts that both loops over maps have (`leaves.rs` and `walks.rs`).

use crate::built_in::{BuiltIn, Comparison, WholeOperation, WrappingOperation};
use crate::in_place::Holds;
use crate::pattern::Pattern;
use crate::tree::{
    Arm, Body, Effects, Expr, ExprId, Literal, PatternId, Step, Variable, VariableId,
};
use crate::ty::{Integer, Ty};
use crate::whole::{ForLoop, Walked};

/// A loop over a map while it is written.
pub(super) struct Rounds<'body> {
    pub(super) body: &'body mut Body,
    pub(super) found: ForLoop,
    /// The variable with the position in the entries that the loop has at the moment.
    pub(super) position: VariableId,
}

impl<'body> Rounds<'body> {
    pub(super) fn new(body: &'body mut Body, found: ForLoop) -> Self {
        let position = variable(body, "position", Ty::Integer(Integer::Usize));
        Self {
            body,
            found,
            position,
        }
    }

    /// The block with these steps before the loop. Each round begins with `end`, and then gives the key and the
    /// value at the position to the body.
    pub(super) fn loop_with(mut self, mut steps: Vec<Step>, end: Step, entry: [ExprId; 2]) -> Expr {
        let zero = self.number(0);
        steps.push(self.keep(self.position, zero));

        let mut round = vec![end];
        let [key, value] = entry;
        round.extend(self.item(key, value));
        let (position, one) = (self.read(self.position), self.number(1));
        let after = self.built_in(
            BuiltIn::Whole(
                WholeOperation::Wrapping(WrappingOperation::Add),
                Integer::Usize,
            ),
            &[position, one],
        );
        round.push(self.assign(self.position, after));
        let body = self.expr(Expr::Block {
            steps: round.into(),
            value: self.found.round,
        });
        let value = self.expr(Expr::Loop {
            id: self.found.id,
            body,
        });
        Expr::Block {
            steps: steps.into(),
            value,
        }
    }

    /// Gives the key, or the pair of the key and its value, to the pattern of the loop.
    fn item(&mut self, key: ExprId, value: ExprId) -> Vec<Step> {
        if matches!(self.found.kind, Walked::Set | Walked::SortedSet) {
            return vec![Step {
                pattern: self.found.item,
                value: key,
            }];
        }
        if let Pattern::Tuple(parts) = &self.body.patterns[self.found.item]
            && let [first, second] = parts[..]
        {
            let step = |pattern, value| Step { pattern, value };
            return vec![step(first, key), step(second, value)];
        }
        let pair = self.expr(Expr::Tuple([key, value].into()));
        vec![Step {
            pattern: self.found.item,
            value: pair,
        }]
    }

    pub(super) fn expr(&mut self, expr: Expr) -> ExprId {
        self.body.expressions.alloc(expr)
    }

    pub(super) fn pattern(&mut self, pattern: Pattern) -> PatternId {
        self.body.patterns.alloc(pattern)
    }

    pub(super) fn read(&mut self, variable: VariableId) -> ExprId {
        self.expr(Expr::Variable(variable))
    }

    pub(super) fn number(&mut self, number: i128) -> ExprId {
        self.expr(Expr::Literal(Literal::Integer(number, Integer::Usize)))
    }

    pub(super) fn built_in(&mut self, function: BuiltIn, arguments: &[ExprId]) -> ExprId {
        self.expr(Expr::BuiltIn {
            function,
            arguments: arguments.into(),
            effects: Effects::none(),
        })
    }

    pub(super) fn same(&mut self, left: ExprId, right: ExprId) -> ExprId {
        self.expr(Expr::Compare {
            operator: Comparison::Equal,
            ty: Ty::Integer(Integer::Usize),
            left,
            right,
        })
    }

    /// `let variable = value`
    pub(super) fn keep(&mut self, variable: VariableId, value: ExprId) -> Step {
        Step {
            pattern: self.pattern(Pattern::Variable(variable, None)),
            value,
        }
    }

    /// `variable = value`
    pub(super) fn assign(&mut self, variable: VariableId, value: ExprId) -> Step {
        Step {
            pattern: self.pattern(Pattern::Any),
            value: self.expr(Expr::Assign { variable, value }),
        }
    }

    /// `if condition { value }`
    pub(super) fn when(&mut self, condition: ExprId, value: ExprId) -> Step {
        let nothing = self.expr(Expr::Literal(Literal::Unit));
        let yes = self.pattern(Pattern::Literal(Literal::Bool(true)));
        let no = self.pattern(Pattern::Any);
        let arm = |pattern, value| Arm {
            pattern,
            condition: None,
            value,
        };
        let value = self.expr(Expr::Match {
            value: condition,
            arms: [arm(yes, value), arm(no, nothing)].into(),
        });
        Step {
            pattern: self.pattern(Pattern::Any),
            value,
        }
    }
}

/// A new variable that changes.
pub(super) fn variable(body: &mut Body, name: &str, ty: Ty) -> VariableId {
    body.variables.alloc(Variable {
        name: name.to_owned(),
        ty,
        is_mutable: true,
        holds: Holds::Value,
    })
}
