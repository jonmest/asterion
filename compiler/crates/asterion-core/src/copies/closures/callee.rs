//! The functions whose code can come to the place of a call.

use std::slice;

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::in_place;
use crate::tree::{Body, Expr, ExprId, Function, Program, VariableId};
use crate::ty::{FunctionType, Ty};

/// How many expressions a function can have.
const SIZE: usize = 150;

/// A function that calls functions that it gets.
pub(super) struct Callee {
    pub(super) function: Function,
    pub(super) ty: FunctionType,
    /// For each parameter, how often the code calls it, or `None` if it does something else with
    /// it as well, or if it is no function.
    pub(super) called: Vec<Option<usize>>,
    /// The effects that its code names, and not only a type parameter that stands for them.
    effects: Vec<ItemId>,
    /// Whether it tells another function what a type parameter for effects stands for. That one can
    /// name effects too.
    passes_effects_on: bool,
}

impl Callee {
    /// Whether the effects of a call mean the same in its code as where the call is. If a type
    /// parameter stands for an effect that the code also names, only a call keeps the two apart: the
    /// failure of a block that the function gets goes past what the function itself catches.
    pub(super) fn keeps_effects_apart(&self, types: &[Ty]) -> bool {
        let is_effect = |ty: &Ty| matches!(ty, Ty::Row(row) if !row.is_empty());
        if self.passes_effects_on && types.iter().any(is_effect) {
            return false;
        }
        let mut seen = self.effects.clone();
        for ty in types {
            let Ty::Row(row) = ty else {
                continue;
            };
            for effect in row {
                let Ty::Effect { id, .. } = effect else {
                    continue;
                };
                if seen.contains(id) {
                    return false;
                }
                seen.push(*id);
            }
        }
        true
    }
}

/// All of them in a program.
pub(super) fn all(program: &Program) -> UnorderedMap<ItemId, Callee> {
    let mut types = UnorderedMap::default();
    for ty in &program.declared.functions {
        types.insert(ty.id, ty);
    }
    let mut found = UnorderedMap::default();
    for function in &program.functions {
        let Some(ty) = types.get(&function.id) else {
            continue;
        };
        let takes_function = |ty: &Ty| matches!(ty, Ty::Function { .. });
        if !ty.parameters.iter().any(takes_function) {
            continue;
        }
        let Some(code) = code_of(&function.body, SIZE) else {
            continue;
        };
        if !code.iter().all(|id| can_move(function, *id)) {
            continue;
        }
        let called: Vec<_> = (function.body.parameters.iter().zip(&ty.parameters))
            .map(|(parameter, ty)| {
                let calls = calls_of(&function.body, &code, *parameter);
                calls.filter(|_| takes_function(ty))
            })
            .collect();
        if called.iter().flatten().any(|count| *count > 0) {
            let ready = Callee {
                function: function.clone(),
                ty: (*ty).clone(),
                called,
                effects: effects_of(&function.body),
                passes_effects_on: passes_effects_on(&function.body),
            };
            found.insert(function.id, ready);
        }
    }
    found
}

/// Whether a call in the code of a function has effects among its types.
fn passes_effects_on(body: &Body) -> bool {
    body.expressions.iter().any(|(_, expression)| {
        let (Expr::Call { used, .. } | Expr::Function(used)) = expression else {
            return false;
        };
        let mut types = used.types.iter();
        types.any(|ty| matches!(ty, Ty::Row(row) if !row.is_empty()))
    })
}

/// The effects that the code of a function names.
fn effects_of(body: &Body) -> Vec<ItemId> {
    let calls = body.expressions.iter().filter_map(|(_, expression)| {
        let (Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. }
        | Expr::Perform { effects, .. }) = expression
        else {
            return None;
        };
        Some(&effects.row)
    });
    let caught = body.variables.iter().map(|(_, variable)| &variable.ty);
    let mut found = Vec::new();
    for ty in calls.chain(caught).chain([&body.effects]) {
        let row = if let Ty::Row(row) = ty {
            row
        } else {
            slice::from_ref(ty)
        };
        for effect in row {
            if let Ty::Effect { id, .. } = effect
                && !found.contains(id)
            {
                found.push(*id);
            }
        }
    }
    found
}

/// The expressions that some code consists of. `None` if there are more than `most`.
pub(super) fn code_of(body: &Body, most: usize) -> Option<Vec<ExprId>> {
    code_from(body, body.value, most)
}

/// The expressions of the code at `start`.
pub(super) fn code_from(body: &Body, start: ExprId, most: usize) -> Option<Vec<ExprId>> {
    let mut found = UnorderedSet::default();
    let mut all = Vec::new();
    let mut left = vec![start];
    while let Some(id) = left.pop() {
        if !found.insert(id) {
            continue;
        }
        all.push(id);
        if all.len() > most {
            return None;
        }
        let children = in_place::children(&body.expressions[id]).into_iter();
        left.extend(children.map(|link| link.expr));
    }
    Some(all)
}

/// Whether an expression of a function can be in another one. Code that a handler stops or continues
/// belongs to the function that it is in, and a function that calls itself would come again and
/// again.
fn can_move(function: &Function, id: ExprId) -> bool {
    let expression = &function.body.expressions[id];
    if let Expr::Call { used, .. } | Expr::Function(used) = expression {
        return used.function != function.id;
    }
    !matches!(
        expression,
        Expr::Handle { .. } | Expr::Resume(_) | Expr::Defer { .. }
    )
}

/// How often some code calls a variable that is a function. `None` if it is used in another way.
fn calls_of(body: &Body, code: &[ExprId], variable: VariableId) -> Option<usize> {
    if body.variables[variable].is_mutable {
        return None;
    }
    let is_it = |id: ExprId| body.expressions[id] == Expr::Variable(variable);
    let calls = code.iter().filter(
        |id| matches!(&body.expressions[**id], Expr::Apply { function, .. } if is_it(*function)),
    );
    let reads = code.iter().filter(|id| is_it(**id));
    let calls = calls.count();
    (calls == reads.count()).then_some(calls)
}
