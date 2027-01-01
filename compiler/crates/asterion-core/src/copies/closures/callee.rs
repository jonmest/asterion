//! The functions whose code can come to the place of a call.

use std::slice;

use asterion_span::{ItemId, UnorderedMap};

use crate::copies::body;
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
    /// What it does with a state that a function makes a new one of in each round, as `fold` has it.
    pub(super) state: Option<State>,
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

/// A step `state = combine(state, item)`, whose variable nobody else has.
#[derive(Clone, Copy)]
pub(super) struct State {
    /// The position of the parameter `combine`.
    pub(super) function: usize,
    /// The position of the state among the arguments of `combine`.
    pub(super) argument: usize,
}

/// The functions of the library with a [`State`].
pub(super) fn with_state(program: &Program) -> UnorderedMap<ItemId, Callee> {
    let types = types_of(program);
    let mut functions = UnorderedMap::default();
    for function in &program.functions {
        functions.insert(function.id, function);
    }
    let mut found = UnorderedMap::default();
    for function in &program.functions {
        let assigns = (function.body.expressions.iter()).any(|(_, expression)| {
            matches!(expression, Expr::Assign { value, .. }
                if matches!(function.body.expressions[*value], Expr::Apply { .. }))
        });
        if assigns
            && function.body.places.is_of_library()
            && let Some(ty) = types.get(&function.id)
            && let Some(callee) = callee(function, ty, Kind::States(&functions))
        {
            found.insert(function.id, callee);
        }
    }
    found
}

/// All of them in a program.
pub(super) fn all(program: &Program) -> UnorderedMap<ItemId, Callee> {
    let types = types_of(program);
    let mut found = UnorderedMap::default();
    for function in &program.functions {
        let Some(ty) = types.get(&function.id) else {
            continue;
        };
        if let Some(callee) = callee(function, ty, Kind::All) {
            found.insert(function.id, callee);
        }
    }
    found
}

fn types_of(program: &Program) -> UnorderedMap<ItemId, &FunctionType> {
    let mut types = UnorderedMap::default();
    for ty in &program.declared.functions {
        types.insert(ty.id, ty);
    }
    types
}

/// What a function has to be to come to the place of a call.
#[derive(Clone, Copy)]
enum Kind<'program> {
    /// One that calls a function that it gets.
    All,
    /// One with a [`State`]. It can also go through a stream, which it closes with a `defer`.
    States(&'program UnorderedMap<ItemId, &'program Function>),
}

fn callee(function: &Function, ty: &FunctionType, kind: Kind<'_>) -> Option<Callee> {
    let takes_function = |ty: &Ty| matches!(ty, Ty::Function { .. });
    if !ty.parameters.iter().any(takes_function) {
        return None;
    }
    let code = body::code_from(&function.body, function.body.value, SIZE)?;
    let has = |wanted: fn(&Expr) -> bool| {
        let mut code = code.iter().map(|id| &function.body.expressions[*id]);
        code.any(wanted)
    };
    let defers = has(|expression| matches!(expression, Expr::Defer { .. }));
    let may_defer =
        matches!(kind, Kind::States(_)) && !has(|expression| matches!(expression, Expr::Return(_)));
    if defers && !may_defer || !code.iter().all(|id| can_move(function, *id)) {
        return None;
    }
    let called: Vec<_> = (function.body.parameters.iter().zip(&ty.parameters))
        .map(|(parameter, ty)| {
            let calls = calls_of(&function.body, &code, *parameter);
            calls.filter(|_| takes_function(ty))
        })
        .collect();
    let is_called = called.iter().flatten().any(|count| *count > 0);
    let state = state(&function.body, &code, &called);
    let is_wanted = match kind {
        Kind::All => is_called,
        Kind::States(_) => state.is_some(),
    };
    is_wanted.then(|| Callee {
        function: function.clone(),
        ty: ty.clone(),
        state,
        called,
        effects: effects_of(&function.body),
        passes_effects_on: passes_effects_on(&function.body, kind),
    })
}

fn state(body: &Body, code: &[ExprId], called: &[Option<usize>]) -> Option<State> {
    let mut found = code.iter().filter_map(|id| {
        let Expr::Assign { variable, value } = &body.expressions[*id] else {
            return None;
        };
        let Expr::Apply {
            function,
            arguments,
            ..
        } = &body.expressions[*value]
        else {
            return None;
        };
        let is_it = |id: &ExprId, wanted| body.expressions[*id] == Expr::Variable(wanted);
        let mut parameters = body.parameters.iter();
        let function = parameters.position(|parameter| is_it(function, *parameter))?;
        let mut positions = arguments.iter().enumerate();
        let mut own = positions.by_ref().filter(|(_, id)| is_it(id, *variable));
        let (argument, _) = own.next()?;
        let is_alone = own.next().is_none() && called.get(function) == Some(&Some(1));
        is_alone.then_some(State { function, argument })
    });
    found.next()
}

/// Whether a call in the code of a function has effects among its types. For a [`State`], this does not
/// matter if the code of the function that is called names no effect itself, as that of a stream.
fn passes_effects_on(body: &Body, kind: Kind<'_>) -> bool {
    body.expressions.iter().any(|(_, expression)| {
        let (Expr::Call { used, .. } | Expr::Function(used)) = expression else {
            return false;
        };
        if let Kind::States(functions) = kind
            && let Some(called) = functions.get(&used.function)
            && effects_of(&called.body).is_empty()
        {
            return false;
        }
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

/// Whether an expression of a function can be in another one. Code that a handler stops or continues
/// belongs to the function that it is in, and a function that calls itself would come again and
/// again.
fn can_move(function: &Function, id: ExprId) -> bool {
    let expression = &function.body.expressions[id];
    if let Expr::Call { used, .. } | Expr::Function(used) = expression {
        return used.function != function.id;
    }
    !matches!(expression, Expr::Handle { .. } | Expr::Resume(_))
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
