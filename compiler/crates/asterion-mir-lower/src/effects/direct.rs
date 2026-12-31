//! The handlers that functions get as arguments of their own (EFF-08, decision 0117).
//!
//! A function could find the handler of an effect in the object of handlers that it gets, with a search. But if its
//! type names the effect, its caller knows the handler as well as it does. So the caller passes it on beside the
//! object, and an operation is one call through an address. This also goes through the functions of a trait, whose
//! types name their effects for every implementation.
//!
//! A function gets the handler of an effect only if its code needs it: if it performs an operation of the effect, or
//! calls a function that gets the handler. A function of a trait gets it if one of its implementations does.
//!
//! A closure does not know what its caller calls the effects of its type, because they can be a part of a row
//! variable there. So it gets only the object, and looks the handler up. An effect that a row variable hides stays in
//! the object as well: no code performs an operation of it before a function names it.

use asterion_core::{Body, Expr, ExprId, Function as CoreFunction, Program, TraitFunction, Ty};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::code::children;
use crate::problem::Lowered;
use crate::statics;
use crate::types;

/// The effects whose handlers each function gets as arguments, in their order, as its own type writes them.
#[derive(Debug, Default)]
pub(crate) struct Direct {
    of: UnorderedMap<ItemId, Vec<Ty>>,
    /// Those that a function has to look up, also if its code needs them.
    barred: UnorderedSet<Barred>,
}

/// An effect, in all of its versions, in the type of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Barred {
    function: ItemId,
    effect: ItemId,
}

/// A function of a trait, and one that implements it.
struct Pair<'core> {
    wanted: ItemId,
    used: ItemId,
    /// The effects of both.
    rows: [&'core Ty; 2],
}

impl Direct {
    /// What every function of a program gets.
    pub(crate) fn new(core: &Program) -> Self {
        let mut direct = Direct::default();
        let pairs = pairs(core);
        direct.bar(core, &pairs);
        let mut is_changed = true;
        while is_changed {
            is_changed = false;
            for function in &core.functions {
                let needed = direct.needed(core, function);
                is_changed |= direct.add(function.id, needed);
            }
            for pair in &pairs {
                let [row, _] = pair.rows;
                let used = direct.of(pair.used);
                let is_used = |effect: &&Ty| used.iter().any(|other| id_of(other) == id_of(effect));
                let needed = row.parts().filter(is_used).cloned().collect();
                is_changed |= direct.add(pair.wanted, needed);
            }
        }
        direct
    }

    /// The effects whose handlers a function gets, or a function of a trait from its callers.
    pub(crate) fn of(&self, function: ItemId) -> &[Ty] {
        self.of.get(&function).map_or(&[], Vec::as_slice)
    }

    /// Adds what a function needs, and says whether something is new.
    fn add(&mut self, function: ItemId, needed: Vec<Ty>) -> bool {
        let mut all = self.of(function).to_vec();
        let count = all.len();
        for effect in needed {
            if !all.contains(&effect) {
                all.push(effect);
            }
        }
        let is_changed = all.len() > count;
        self.of.insert(function, all);
        is_changed
    }

    /// The effects in the type of a function whose handlers its code needs. If a `handle` in the code handles one of
    /// them as well, the function can get a handler more than it needs.
    fn needed(&self, core: &Program, function: &CoreFunction) -> Vec<Ty> {
        let body = &function.body;
        let row = body.effects.parts();
        let row =
            row.filter(|effect| can_go_on(core, effect) && !self.is_barred(function.id, effect));
        let needed = row.filter(|effect| {
            let mut expressions = body.expressions.iter();
            expressions.any(|(_, expression)| {
                if let Expr::Perform { effects, .. } = expression {
                    effects.row.parts().any(|other| other == *effect)
                } else if let Expr::Call { used, effects, .. } = expression {
                    let mut gets = self.of(used.function).iter();
                    gets.any(|other| id_of(other) == id_of(effect))
                        && effects.row.parts().any(|other| other == *effect)
                } else {
                    false
                }
            })
        });
        needed.cloned().collect()
    }

    fn is_barred(&self, function: ItemId, effect: &Ty) -> bool {
        id_of(effect).is_some_and(|effect| self.barred.contains(&Barred { function, effect }))
    }

    /// Finds the effects that functions look up themselves, because a caller could not say which handler is which.
    fn bar(&mut self, core: &Program, pairs: &[Pair<'_>]) {
        for function in &core.functions {
            if changes_types(function) {
                // The next round of its loop can have other types for the same effect.
                let row = function.body.effects.parts();
                self.bar_all(
                    function.id,
                    row.filter(|effect| statics::has_parameter(effect)),
                );
            }
        }
        for pair in pairs {
            for effect in pair.rows.into_iter().flat_map(Ty::parts) {
                if !pair.tells(effect) {
                    self.bar_all(pair.wanted, [effect].into_iter());
                }
            }
        }
        while pairs.iter().any(|pair| self.agree(pair)) {}
    }

    /// A function of a trait and all of its implementations look the same effects up. Says whether something is new.
    fn agree(&mut self, pair: &Pair<'_>) -> bool {
        let effects = pair.rows.into_iter().flat_map(Ty::parts);
        let functions = [pair.wanted, pair.used];
        let differs = effects.filter(|effect| {
            let [wanted, used] = functions.map(|function| self.is_barred(function, effect));
            wanted != used
        });
        let differs: Vec<&Ty> = differs.collect();
        for function in functions {
            self.bar_all(function, differs.iter().copied());
        }
        !differs.is_empty()
    }

    fn bar_all<'row>(&mut self, function: ItemId, effects: impl Iterator<Item = &'row Ty>) {
        for effect in effects.filter_map(id_of) {
            self.barred.insert(Barred { function, effect });
        }
    }
}

impl Pair<'_> {
    /// Whether the version of an effect in the one type is that in the other: each has only one. What the function of
    /// the trait says of it does not name `Self`, whose text a function as a value would not have.
    fn tells(&self, effect: &Ty) -> bool {
        let [wanted, used] = self.rows;
        let versions = |row: &Ty| {
            let versions = row.parts().filter(|other| id_of(other) == id_of(effect));
            versions.cloned().collect::<Vec<Ty>>()
        };
        let wanted = versions(wanted);
        let names_self = |ty: &Ty| mentions_parameter(ty, "Self");
        wanted.len() == 1 && versions(used).len() <= 1 && !wanted.iter().any(names_self)
    }
}

/// The functions of traits with those that implement them.
fn pairs(core: &Program) -> Vec<Pair<'_>> {
    let functions = core.functions.iter();
    let functions = functions.map(|function| (function.id, &function.body.effects));
    let mut rows: UnorderedMap<ItemId, &Ty> = UnorderedMap::default();
    for (id, row) in functions {
        rows.insert(id, row);
    }
    let mut wanted: UnorderedMap<ItemId, &TraitFunction> = UnorderedMap::default();
    let of_traits = core.traits.iter();
    let of_traits = of_traits.flat_map(|declared| &declared.functions);
    for function in of_traits {
        wanted.insert(function.id, function);
    }
    let members = core.implementations.iter().flat_map(|of| &of.functions);
    let pairs = members.filter_map(|member| {
        let row = &wanted.get(&member.wanted)?.effects;
        let used = member.used.function;
        // An `opaque` type uses the function of the trait for the type inside (MOD-17).
        let of_trait = wanted.get(&used).map(|function| &function.effects);
        let of_used = rows
            .get(&used)
            .copied()
            .filter(|_| member.used.member.is_none());
        Some(Pair {
            wanted: member.wanted,
            used,
            rows: [row, of_used.or(of_trait)?],
        })
    });
    pairs.collect()
}

/// Whether a function ends with a call of itself that passes other types than it got.
fn changes_types(function: &CoreFunction) -> bool {
    let calls = function.body.tail_calls(function.id);
    calls.iter().any(|call| {
        let Expr::Call { used, .. } = &function.body.expressions[*call] else {
            return true;
        };
        let mut types = function.type_parameters.iter().zip(&used.types);
        types.any(|(name, ty)| {
            let own = Ty::Parameter(name.clone());
            *ty != own && *ty != Ty::Row(Box::new([own]))
        })
    })
}

/// The declaration of an effect.
pub(crate) fn id_of(effect: &Ty) -> Option<ItemId> {
    if let Ty::Effect { id, .. } = effect {
        Some(*id)
    } else {
        None
    }
}

/// Whether the handler of an effect is worth an argument: whether code goes on after one of its operations. An
/// operation that never comes back happens at most once. An effect with a row inside, as `Keep[Job[E]]`, is looked up,
/// because its key is not known everywhere.
pub(crate) fn can_go_on(core: &Program, effect: &Ty) -> bool {
    let mut declared = core.declared.effects.iter();
    let declaration = declared.find(|other| Some(other.id) == id_of(effect));
    !effect.parts().any(has_row)
        && declaration.is_some_and(|declaration| {
            let mut operations = declaration.operations.iter();
            operations.any(|operation| operation.result != Ty::Never)
        })
}

fn has_row(ty: &Ty) -> bool {
    matches!(ty, Ty::Row(_)) || ty.parts().any(has_row)
}

fn mentions_parameter(ty: &Ty, parameter: &str) -> bool {
    matches!(ty, Ty::Parameter(name) if name == parameter)
        || ty.parts().any(|part| mentions_parameter(part, parameter))
}

/// Whether code uses the handler of an effect of the function around it, which no `handle` in the code catches. A
/// closure in it does not, because its handlers come from where it is called.
pub(crate) fn uses(body: &Body, code: ExprId, effect: &Ty) -> Lowered<bool> {
    let mut left = vec![code];
    while let Some(id) = left.pop() {
        let expression = &body.expressions[id];
        if let Expr::Closure { .. } = expression {
            continue;
        }
        if let Expr::Call { effects, .. }
        | Expr::Apply { effects, .. }
        | Expr::BuiltIn { effects, .. }
        | Expr::Perform { effects, .. } = expression
        {
            let mut caught = effects.handlers.iter();
            let is_caught = caught.any(|variable| body.variables[*variable].ty == *effect);
            if !is_caught && types::effects_of(&effects.row)?.contains(effect) {
                return Ok(true);
            }
        }
        left.extend(children::children(expression));
    }
    Ok(false)
}
