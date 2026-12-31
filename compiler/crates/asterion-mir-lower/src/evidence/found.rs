//! The types that implementations choose, for types that are known (TYP-34).
//!
//! A declaration such as `type Firsts[I: Iter] = { first: Option[I.Item] }` says `I.Item`, which
//! is known where the type is used: for `Firsts[Array[i32]]` it is the type that the implementation
//! of `Iter` for `Array[i32]` chooses. The checker has proved that there is one such
//! implementation, so the code finds it by matching the type that it is for.

use asterion_core::{Associated, Choice, Implementation, Ty};

use crate::context::Context;
use crate::problem::{Feature, Lowered, Problem};

/// How many implementations can lead to one another, before the search gives up.
const DEPTH: usize = 16;

impl Context<'_> {
    /// A type that a declaration writes with type parameters, with what these stand for. A chosen
    /// type of a type parameter becomes the one that the implementation for its type chooses, or,
    /// where the type is a type parameter of the caller, the chosen type of that.
    pub(crate) fn declared(&self, ty: &Ty, names: &[String], arguments: &[Ty]) -> Lowered<Ty> {
        declared(&self.core.declared.choices, ty, (names, arguments))
    }
}

/// A type that a declaration writes with type parameters, with what these stand for, where the
/// implementations are known but no context is.
pub(crate) fn declared(choices: &[Choice], ty: &Ty, given: (&[String], &[Ty])) -> Lowered<Ty> {
    search(choices, ty, given, DEPTH)
}

fn search(choices: &[Choice], ty: &Ty, given: (&[String], &[Ty]), depth: usize) -> Lowered<Ty> {
    let (names, arguments) = given;
    let mut leaf = |ty: &Ty| -> Lowered<Option<Ty>> {
        match ty {
            Ty::Parameter(name) => {
                let position = names.iter().position(|other| other == name);
                Ok(position.and_then(|at| arguments.get(at)).cloned())
            }
            Ty::Associated(chosen) => {
                let position = names.iter().position(|other| *other == chosen.of);
                let Some(position) = position else {
                    return Ok(None);
                };
                let argument = arguments.get(position);
                let argument =
                    argument.ok_or(Problem::Broken("a type parameter without a type"))?;
                chosen_of(choices, chosen, argument, depth).map(Some)
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Named { .. }
            | Ty::Array(_)
            | Ty::Tuple(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(None),
        }
    };
    ty.rebuild(&mut leaf)
}

/// The type that `chosen` is for `argument`, which stands for the type parameter before the dot.
fn chosen_of(choices: &[Choice], chosen: &Associated, argument: &Ty, depth: usize) -> Lowered<Ty> {
    if let Ty::Parameter(name) = argument {
        let mut renamed = chosen.clone();
        renamed.of.clone_from(name);
        return Ok(Ty::Associated(renamed));
    }
    let of = chosen.path.last().copied();
    let of = of.ok_or(Problem::Broken("an empty path"))?;
    let depth = depth
        .checked_sub(1)
        .ok_or(Problem::NotYet(Feature::AssociatedType))?;
    let of_trait = choices.iter().filter(|other| other.of == of);
    for choice in of_trait {
        let mut found = vec![None; choice.type_parameters.len()];
        let names = &choice.type_parameters;
        if !unify(&choice.target, argument, names, &mut found) {
            continue;
        }
        let arguments: Option<Vec<Ty>> = found.into_iter().collect();
        let arguments = arguments.ok_or(Problem::Broken("a type parameter that is not fixed"))?;
        let wanted = choice.types.iter().find(|ty| ty.name == chosen.name);
        let wanted = wanted.ok_or(Problem::Broken("an implementation without a chosen type"))?;
        return search(choices, &wanted.ty, (names, &arguments), depth);
    }
    Err(Problem::NotYet(Feature::AssociatedType))
}

/// Whether an implementation is one for a type.
pub(super) fn is_for(own: &Implementation, ty: &Ty) -> bool {
    let names = &own.type_parameters;
    unify(&own.target, ty, names, &mut vec![None; names.len()])
}

/// Whether `actual` is what the type `pattern` stands for, if its type parameters `names` stand for
/// the types in `found`, which this fills in.
fn unify(pattern: &Ty, actual: &Ty, names: &[String], found: &mut [Option<Ty>]) -> bool {
    match pattern {
        Ty::Parameter(name) => {
            let slot = names
                .iter()
                .position(|other| other == name)
                .and_then(|at| found.get_mut(at));
            match slot {
                Some(slot @ None) => {
                    *slot = Some(actual.clone());
                    true
                }
                Some(Some(known)) => known == actual,
                None => pattern == actual,
            }
        }
        Ty::Named {
            id,
            arguments: left,
            ..
        } => {
            let Ty::Named {
                id: other,
                arguments: right,
                ..
            } = actual
            else {
                return false;
            };
            id == other && unify_all(left, right, names, found)
        }
        Ty::Array(left) => {
            let Ty::Array(right) = actual else {
                return false;
            };
            unify(left, right, names, found)
        }
        Ty::Tuple(left) => {
            let Ty::Tuple(right) = actual else {
                return false;
            };
            unify_all(left, right, names, found)
        }
        Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Associated(_)
        | Ty::Function { .. }
        | Ty::Row(_)
        | Ty::Effect { .. } => pattern == actual,
    }
}

/// Whether all of these types are what the patterns stand for.
fn unify_all(left: &[Ty], right: &[Ty], names: &[String], found: &mut [Option<Ty>]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(pattern, actual)| unify(pattern, actual, names, found))
}
