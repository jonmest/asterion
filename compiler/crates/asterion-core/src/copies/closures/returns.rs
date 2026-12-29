//! `return` in code that is no function of its own any more: the value goes into a variable, and the
//! code ends with a `break` of a loop around it that runs once.

use crate::in_place::{self, Holds};
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Literal, LoopId, Program, Step, Variable, VariableId};
use crate::ty::{Definition, Ty};

/// Where the value of a `return` goes.
#[derive(Clone, Copy)]
pub(super) struct Exit {
    result: VariableId,
    around: LoopId,
}

impl Exit {
    /// The variable for a result of the type `ty`, which has `blank` until the code gives one.
    pub(super) fn new(body: &mut Body, ty: Ty, around: LoopId) -> Self {
        let result = body.variables.alloc(Variable {
            name: "result".to_owned(),
            ty,
            is_mutable: true,
            holds: Holds::Value,
        });
        Self { result, around }
    }

    /// What `return value` becomes.
    pub(super) fn leave(self, body: &mut Body, value: ExprId) -> Expr {
        let change = body.expressions.alloc(Expr::Assign {
            variable: self.result,
            value,
        });
        let step = Step {
            pattern: body.patterns.alloc(Pattern::Any),
            value: change,
        };
        Expr::Block {
            steps: [step].into(),
            value: body.expressions.alloc(Expr::Break(self.around)),
        }
    }

    /// The code with the value `value`, in which `return` is what `leave` gives.
    pub(super) fn around(self, body: &mut Body, blank: Expr, value: ExprId) -> Expr {
        let last = self.leave(body, value);
        let last = body.expressions.alloc(last);
        let once = body.expressions.alloc(Expr::Loop {
            id: self.around,
            body: last,
        });
        let steps = [
            Step {
                pattern: (body.patterns).alloc(Pattern::Variable(self.result, None)),
                value: body.expressions.alloc(blank),
            },
            Step {
                pattern: body.patterns.alloc(Pattern::Any),
                value: once,
            },
        ];
        Expr::Block {
            steps: steps.into(),
            value: body.expressions.alloc(Expr::Variable(self.result)),
        }
    }
}

/// The `return`s of the function that some code is directly in, and not those of closures in it.
pub(super) fn returns(body: &Body, start: ExprId) -> Vec<ExprId> {
    let mut found = Vec::new();
    let mut left = vec![start];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        if let Expr::Return(_) = expression {
            found.push(id);
        }
        let children = in_place::children(expression).into_iter();
        let here = children.filter(|link| link.reach == in_place::Reach::Here);
        left.extend(here.map(|link| link.expr));
    }
    found
}

/// Any value of a type, which nothing reads. `None` if a type has none that can be written.
pub(super) fn blank(program: &Program, ty: &Ty) -> Option<Expr> {
    Some(match ty {
        Ty::Char
        | Ty::Never
        | Ty::Parameter(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function { .. }
        | Ty::Row(_)
        | Ty::Effect { .. } => return None,
        Ty::Bool => Expr::Literal(Literal::Bool(false)),
        Ty::Integer(integer) => Expr::Literal(Literal::Integer(0, *integer)),
        Ty::Float(float) => Expr::Literal(Literal::Float("0.0".to_owned(), *float)),
        Ty::String => Expr::Literal(Literal::String(String::new())),
        Ty::Unit => Expr::Literal(Literal::Unit),
        Ty::Array(_) => Expr::Array {
            ty: ty.clone(),
            elements: Box::default(),
        },
        // A variant without fields, such as `None`.
        Ty::Named { id, .. } => {
            let mut types = program.declared.types.iter();
            let declared = types.find(|declared| declared.id == *id)?;
            let Definition::Sum(variants) = &declared.definition else {
                return None;
            };
            let mut variants = variants.iter();
            let empty = variants.find(|variant| variant.fields.is_empty())?;
            Expr::Create {
                ty: ty.clone(),
                variant: Some(empty.name.clone()),
                fields: Box::default(),
            }
        }
    })
}
