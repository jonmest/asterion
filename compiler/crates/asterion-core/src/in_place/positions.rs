//! Gives the position of a step on an element one name (EXP-07).
//!
//! ```text
//! rows[n % 2].items = rows[n % 2].items.push(n)
//! ```
//!
//! The position is written twice, and so it is calculated twice. The step changes `items` in place only if both are the
//! same position, and the other parts of this pass see that only by the name of a variable. The first one already has
//! such a name, `position`. This part puts the name where the same calculation stands again, as long as nothing in
//! between can change a variable that it reads. As the first one has not failed, the second one could not fail either.

use asterion_span::UnorderedSet;

use crate::built_in::{Arithmetic, BuiltIn};
use crate::in_place::library::Library;
use crate::in_place::tree::{self, Reach};
use crate::in_place::users::Region;
use crate::in_place::variables::Code;
use crate::tree::{Body, Expr, ExprId, VariableId};
use crate::ty::Number;

/// Changes a body.
pub(super) fn name(body: &mut Body, library: &Library) {
    for (again, position) in found(body, library) {
        body.expressions[again] = Expr::Variable(position);
    }
}

/// The calculations that stand again, each with the variable that has the result.
fn found(body: &Body, library: &Library) -> Vec<(ExprId, VariableId)> {
    let mut exprs = body.expressions.iter();
    if !exprs.any(|(_, expr)| !replaced_at(body, expr).is_empty()) {
        return Vec::new();
    }
    let code = Code::new(body, library);
    let mut found = Vec::new();
    // In `grid[n % 2][n % 2]`, two positions have the same calculation. The outer one comes first, and gets it.
    let mut named = UnorderedSet::default();
    for block in code.tree.all() {
        let Expr::Block { steps, value } = &body.expressions[*block] else {
            continue;
        };
        for (at, step) in steps.iter().enumerate() {
            let Some(position) = tree::kept(body, *step) else {
                continue;
            };
            let Some(inputs) = inputs(&code, step.value).filter(|_| !is_plain(body, step.value))
            else {
                continue;
            };
            let later = steps.iter().skip(at + 1).map(|step| step.value);
            let later: Vec<ExprId> = later.chain([*value]).collect();
            let walk = Walk {
                code: &code,
                position,
                index: step.value,
                inputs,
            };
            if walk.is_position(&later) {
                let again = walk.again(later).into_iter();
                found.extend(again.filter(|(again, _)| named.insert(*again)));
            }
        }
    }
    found
}

/// The variables with the positions at which an expression replaces an element of an array: two for `grid[i][j] = x`,
/// which puts a changed row into the changed grid.
fn replaced_at<'body>(body: &'body Body, mut expr: &'body Expr) -> Vec<VariableId> {
    let mut positions = Vec::new();
    while let Expr::BuiltIn {
        function: BuiltIn::ArrayWith,
        arguments,
        ..
    } = expr
        && let [_, position, value, ..] = arguments.as_ref()
    {
        if let Expr::Variable(position) = body.expressions[*position] {
            positions.push(position);
        }
        expr = &body.expressions[*value];
    }
    positions
}

/// What a calculation does, without the parts that it does it with. Where it is in the code does not matter.
#[derive(PartialEq)]
enum Does<'body> {
    /// A constant or a variable.
    Reads(&'body Expr),
    Field(&'body str),
    Arithmetic(Arithmetic, Number),
    Element,
    Length,
}

/// A calculation and its parts, if it gives the same each time as long as its variables stay the same.
fn does<'body>(code: &Code<'body>, expr: ExprId) -> Option<(Does<'body>, Vec<ExprId>)> {
    let expr = &code.body.expressions[expr];
    if matches!(expr, Expr::Literal(_) | Expr::Variable(_)) {
        return Some((Does::Reads(expr), Vec::new()));
    }
    if let Expr::Field { value, name } = expr {
        return Some((Does::Field(name), vec![*value]));
    }
    if let Expr::Arithmetic {
        operator,
        ty,
        left,
        right,
        ..
    } = expr
    {
        return Some((Does::Arithmetic(*operator, *ty), vec![*left, *right]));
    }
    let (function, arguments) = if let Expr::BuiltIn {
        function,
        arguments,
        ..
    } = expr
    {
        (*function, arguments)
    } else if let Expr::Call {
        used, arguments, ..
    } = expr
    {
        (code.library.wrapped(used)?, arguments)
    } else {
        return None;
    };
    if function == BuiltIn::ArrayElement
        && let [array, index, ..] = arguments.as_ref()
    {
        Some((Does::Element, vec![*array, *index]))
    } else if function == BuiltIn::ArrayLength {
        Some((Does::Length, arguments.to_vec()))
    } else {
        None
    }
}

/// Whether a position is a constant or a variable that never changes. The other parts of this pass know that it is
/// the same everywhere.
fn is_plain(body: &Body, position: ExprId) -> bool {
    let position = &body.expressions[position];
    if let Expr::Variable(variable) = position {
        return !body.variables[*variable].is_mutable;
    }
    matches!(position, Expr::Literal(_))
}

/// The variables that a calculation reads and that can change. `None` if it is no such calculation, or if not all code
/// that changes one of them is known.
fn inputs<'code>(code: &'code Code<'_>, calculation: ExprId) -> Option<Vec<Region<'code>>> {
    let mut inputs = Vec::new();
    let mut left = vec![calculation];
    while let Some(expr) = left.pop() {
        let (does, parts) = does(code, expr)?;
        if let Does::Reads(Expr::Variable(variable)) = does
            && code.body.variables[*variable].is_mutable
        {
            inputs.push(code.region(*variable)?);
        }
        left.extend(parts);
    }
    Some(inputs)
}

/// The search in the code after a position was calculated.
struct Walk<'code, 'body> {
    code: &'code Code<'body>,
    /// The variable with the position, and its calculation.
    position: VariableId,
    index: ExprId,
    /// The variables that it reads and that can change, each with the code that can change it.
    inputs: Vec<Region<'code>>,
}

impl Walk<'_, '_> {
    /// Whether one of these expressions replaces an element at the position.
    fn is_position(&self, later: &[ExprId]) -> bool {
        let body = self.code.body;
        later.iter().any(|step| {
            let step = &body.expressions[*step];
            let replaced = if let Expr::Assign { value, .. } = step {
                &body.expressions[*value]
            } else {
                step
            };
            replaced_at(body, replaced).contains(&self.position)
        })
    }

    /// Where the calculation stands again in code that runs in this order, before one of its variables changes.
    fn again(&self, code: Vec<ExprId>) -> Vec<(ExprId, VariableId)> {
        let body = self.code.body;
        let mut again = Vec::new();
        let mut left: Vec<(ExprId, bool)> =
            code.into_iter().rev().map(|expr| (expr, false)).collect();
        while let Some((expr, is_done)) = left.pop() {
            if is_done {
                if self.changes(expr) {
                    break;
                }
                continue;
            }
            if self.is_same(expr) {
                if !self.code.tree.is_repeated(expr) {
                    again.push((expr, self.position));
                }
                continue;
            }
            // Its end comes before its start again.
            if matches!(body.expressions[expr], Expr::Loop { .. }) && !self.inputs.is_empty() {
                break;
            }
            left.push((expr, true));
            let children = tree::children(&body.expressions[expr]).into_iter().rev();
            let here = children.filter(|link| link.reach == Reach::Here);
            left.extend(here.map(|link| (link.expr, false)));
        }
        again
    }

    /// Whether an expression changes a variable of the calculation, or runs other code that can.
    fn changes(&self, expr: ExprId) -> bool {
        self.inputs.iter().any(|input| input.changes(expr))
    }

    fn is_same(&self, expr: ExprId) -> bool {
        let mut left = vec![(expr, self.index)];
        while let Some((one, other)) = left.pop() {
            let pair = does(self.code, one).zip(does(self.code, other));
            let Some(((does, parts), (other_does, other_parts))) = pair else {
                return false;
            };
            if does != other_does || parts.len() != other_parts.len() {
                return false;
            }
            left.extend(parts.into_iter().zip(other_parts));
        }
        true
    }
}
