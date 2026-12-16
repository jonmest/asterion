//! The parameters of generic functions that only exist in JavaScript.

use asterion_core::{Body, Effects, Expr, Function, Program, Ty};
use asterion_span::{ItemId, UnorderedMap};

/// What a function needs to know about one of its type parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Need {
    /// The type as text, for the keys of handlers.
    Text,
    /// The mark under which the handlers for these effects are found. With it, a failure that the
    /// type parameter hides passes through a handler for the same kind (EFF-30).
    Mark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hidden {
    /// The position of the type parameter.
    pub(crate) position: usize,
    pub(crate) need: Need,
}

/// The hidden parameters of all functions.
#[derive(Debug, Default)]
pub(crate) struct HiddenParameters(UnorderedMap<ItemId, Vec<Hidden>>);

/// A function that is used, and its type arguments.
pub(crate) struct Use<'program> {
    function: ItemId,
    pub(crate) types: &'program [Ty],
}

impl HiddenParameters {
    /// A function needs what its own code needs, and what the functions it uses need. This goes on
    /// until nothing changes, because functions can use each other in circles.
    pub(crate) fn new(program: &Program) -> Self {
        let mut result = Self::default();
        let mut is_changed = true;
        while is_changed {
            is_changed = false;
            for function in &program.functions {
                let needs = result.needs(function);
                if needs.len() > result.of(function.id).len() {
                    result.0.insert(function.id, needs);
                    is_changed = true;
                }
            }
        }
        result
    }

    pub(crate) fn of(&self, function: ItemId) -> &[Hidden] {
        self.0.get(&function).map_or(&[], Vec::as_slice)
    }

    fn needs(&self, function: &Function) -> Vec<Hidden> {
        let mut needs = Vec::new();
        for (position, name) in function.type_parameters.iter().enumerate() {
            if self.needs_text(&function.body, name) {
                let need = Need::Text;
                needs.push(Hidden { position, need });
            }
            if self.needs_mark(&function.body, name) {
                let need = Need::Mark;
                needs.push(Hidden { position, need });
            }
        }
        needs
    }

    fn needs_text(&self, body: &Body, name: &str) -> bool {
        keys_in(body).any(|ty| has(ty, name))
            || self.passes_on(body, Need::Text, |ty| has(ty, name))
    }

    fn needs_mark(&self, body: &Body, name: &str) -> bool {
        let mut expressions = body.expressions.iter();
        let is_mixed = |row: &Ty| has_effect(row, name) && row.parts().count() > 1;
        is_mixed(&body.effects)
            || expressions.any(|(_, expr)| {
                if let Expr::Closure { effects, .. } = expr {
                    return is_mixed(effects);
                }
                let effects = effects_of(expr);
                effects.is_some_and(|effects| {
                    !effects.handlers.is_empty() && has_effect(&effects.row, name)
                })
            })
            || self.passes_on(body, Need::Mark, |ty| single_parameter(ty) == Some(name))
    }

    /// Whether the code uses a function that has this need for a type that `is_wanted`.
    fn passes_on(&self, body: &Body, need: Need, is_wanted: impl Fn(&Ty) -> bool) -> bool {
        uses_in(body).any(|used| {
            let mut hidden = self.of(used.function).iter();
            hidden.any(|hidden| {
                hidden.need == need && used.types.get(hidden.position).is_some_and(&is_wanted)
            })
        })
    }
}

/// The effects that the code of a function needs keys for.
pub(crate) fn keys_in(body: &Body) -> impl Iterator<Item = &Ty> {
    let effects = body.expressions.iter().filter_map(|(_, expr)| {
        let is_operation = matches!(expr, Expr::Perform { .. });
        // An operation looks for its handler if there is none around it. Other calls without one
        // around them pass all handlers on.
        effects_of(expr).filter(|effects| is_operation == effects.handlers.is_empty())
    });
    let effects = effects.flat_map(|effects| effects.row.parts());
    effects.filter(|effect| matches!(effect, Ty::Effect { .. }))
}

/// The functions that the code uses.
pub(crate) fn uses_in(body: &Body) -> impl Iterator<Item = Use<'_>> {
    body.expressions.iter().filter_map(|(_, expr)| {
        if let Expr::Call {
            function, types, ..
        }
        | Expr::Function { function, types } = expr
        {
            let function = *function;
            return Some(Use { function, types });
        }
        None
    })
}

/// The name of the type parameter in `{E}`.
pub(crate) fn single_parameter(row: &Ty) -> Option<&str> {
    let parameter = parameter(row)?;
    (row.parts().count() == 1).then_some(parameter)
}

/// The name of the type parameter in `{Fail[i32] | E}`. A row has at most one (EFF-08).
pub(crate) fn parameter(row: &Ty) -> Option<&str> {
    row.parts().find_map(|effect| {
        if let Ty::Parameter(name) = effect {
            return Some(name.as_str());
        }
        None
    })
}

fn effects_of(expr: &Expr) -> Option<&Effects> {
    if let Expr::Call { effects, .. }
    | Expr::Apply { effects, .. }
    | Expr::Perform { effects, .. } = expr
    {
        return Some(effects);
    }
    None
}

fn has_effect(row: &Ty, name: &str) -> bool {
    parameter(row) == Some(name)
}

/// Whether a type contains a type parameter.
fn has(ty: &Ty, name: &str) -> bool {
    matches!(ty, Ty::Parameter(parameter) if parameter == name)
        || ty.parts().any(|part| has(part, name))
}
