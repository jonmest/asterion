//! Helpers for inspecting, substituting, and matching effect rows (EFF-07, EFF-26).

use std::slice;

use asterion_core::{Associated, ChosenType, Need, Ty};
use asterion_span::ItemId;

/// How a row or row parameter can wait.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum RowWait {
    /// Neither `Async` nor any effect with a waiting handler.
    #[default]
    Never,
    /// Contains an effect with a waiting handler elsewhere, but none currently waiting here.
    Later,
    /// Contains a non-`Async` effect currently handled by a waiting handler.
    Now,
    /// Contains `Async`, so every call site runs in waiting mode.
    Always,
}

impl RowWait {
    /// Whether this row can wait at the current call site.
    pub(crate) fn is_now(self) -> bool {
        matches!(self, Self::Now | Self::Always)
    }

    /// Drops the current-handler bit when computing a function value that may be called later.
    pub(crate) fn as_value(self) -> Self {
        match self {
            Self::Now => Self::Later,
            Self::Never | Self::Later | Self::Always => self,
        }
    }

    /// Short unique suffix letter for non-`Never` states.
    pub(crate) fn tag(self) -> &'static str {
        match self {
            Self::Never => "",
            Self::Later => "l",
            Self::Now => "n",
            Self::Always => "a",
        }
    }
}

/// Which non-`Never` row parameter at `position` affects a compiled copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ParamWait {
    /// Position in the function's or trait function's `type_parameters`.
    pub(crate) position: usize,
    /// Waiting status at that position (never `RowWait::Never`).
    pub(crate) wait: RowWait,
}

/// Effect-row summary of a function or trait function.
#[derive(Debug, Clone)]
pub(crate) struct SignatureInfo {
    /// Names of the type parameters, enclosing ones first.
    pub(crate) type_parameters: Vec<String>,
    /// Declared effect row.
    pub(crate) effects: Ty,
    /// Named `Ty::Effect` entries of `effects`, in canonical row order.
    pub(crate) named_effects: Vec<Ty>,
    /// Positions in `type_parameters` that appear directly in `effects`.
    row_params: Vec<usize>,
    /// Positions in `type_parameters` that influence closures or function values.
    pub(crate) later_params: Vec<usize>,
    /// What the type parameters have to implement, in the order of the evidence of a call.
    pub(crate) needs: Vec<Need>,
}

impl SignatureInfo {
    /// Builds a summary from a function's or trait function's type parameters, row, and needs.
    pub(crate) fn new(type_parameters: &[String], effects: &Ty, needs: &[Need]) -> Self {
        let mut named_effects = Vec::new();
        let mut row_params = Vec::new();
        for effect in parts(effects) {
            match effect {
                Ty::Effect { .. } => named_effects.push(effect.clone()),
                Ty::Parameter(name) => {
                    if let Some(position) = type_parameters.iter().position(|param| param == name) {
                        insert_sorted(&mut row_params, position);
                    }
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
                | Ty::Associated(_)
                | Ty::Tuple(_)
                | Ty::Function { .. }
                | Ty::Row(_) => {}
            }
        }
        Self {
            type_parameters: type_parameters.to_vec(),
            effects: effects.clone(),
            named_effects,
            row_params,
            later_params: Vec::new(),
            needs: needs.to_vec(),
        }
    }

    /// Whether the type parameter at `position` appears directly in the declared effect row.
    pub(crate) fn param_in_row(&self, position: usize) -> bool {
        self.row_params.contains(&position)
    }

    /// Whether `Later` vs `Never` (and `Always` vs `Now`) can change this item's generated code.
    pub(crate) fn uses_later(&self, position: usize) -> bool {
        self.later_params.contains(&position)
    }

    /// Records that `position` affects closures or function values.
    pub(crate) fn mark_later(&mut self, position: usize) -> bool {
        insert_sorted(&mut self.later_params, position)
    }

    /// Collapses `wait` distinctions that cannot change the generated code for this parameter.
    pub(crate) fn normalize(&self, position: usize, wait: RowWait) -> RowWait {
        match (self.param_in_row(position), self.uses_later(position), wait) {
            (false, false, _)
            | (true, false, RowWait::Never | RowWait::Later)
            | (false, true, RowWait::Never) => RowWait::Never,
            (true, false, RowWait::Now | RowWait::Always) => RowWait::Now,
            (false, true, RowWait::Later | RowWait::Now) => RowWait::Later,
            (false, true, RowWait::Always) => RowWait::Always,
            (true, true, other) => other,
        }
    }

    /// Whether a copy with `params` and `effects` compiles to (or may return) a generator.
    pub(crate) fn is_waiting(
        &self,
        params: &[ParamWait],
        effects: &[usize],
        async_effect: ItemId,
    ) -> bool {
        !effects.is_empty()
            || self
                .named_effects
                .iter()
                .any(|ty| matches!(ty, Ty::Effect { id, .. } if *id == async_effect))
            || params
                .iter()
                .any(|param| param.wait.is_now() && self.param_in_row(param.position))
    }
}

/// Maps a trait function's type parameters and `Self` associated types to an implementation member.
pub(crate) struct MemberMap<'program> {
    /// Type parameters of the trait function (`Self` is at 0).
    pub(crate) wanted: &'program [String],
    /// Type parameters of the member function or inner trait function.
    pub(crate) target: &'program [String],
    /// Number of enclosing type parameters of `target`.
    pub(crate) outer: usize,
    /// Associated types chosen by the implementation.
    pub(crate) chosen: &'program [ChosenType],
}

impl MemberMap<'_> {
    /// Rewrites a trait-level type into the member's type parameter names and chosen types.
    pub(crate) fn map(&self, ty: &Ty) -> Ty {
        match ty {
            Ty::Parameter(name) => self.parameter(name, ty),
            Ty::Associated(associated) if associated.of == "Self" => self
                .chosen
                .iter()
                .find(|entry| entry.name == associated.name)
                .map_or_else(|| ty.clone(), |entry| entry.ty.clone()),
            Ty::Named {
                id,
                name,
                arguments,
            } => Ty::Named {
                id: *id,
                name: name.clone(),
                arguments: self.map_all(arguments),
            },
            Ty::Effect {
                id,
                name,
                arguments,
            } => Ty::Effect {
                id: *id,
                name: name.clone(),
                arguments: self.map_all(arguments),
            },
            Ty::Array(element) => Ty::Array(Box::new(self.map(element))),
            Ty::Tuple(items) => Ty::Tuple(self.map_all(items)),
            Ty::Row(items) => Ty::Row(self.map_all(items)),
            Ty::Function {
                parameters,
                result,
                effects,
            } => Ty::Function {
                parameters: self.map_all(parameters),
                result: Box::new(self.map(result)),
                effects: Box::new(self.map(effects)),
            },
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Associated(_) => ty.clone(),
        }
    }

    fn parameter(&self, name: &str, original: &Ty) -> Ty {
        let Some(inner) = self
            .wanted
            .iter()
            .position(|param| param == name)
            .and_then(|position| position.checked_sub(1))
        else {
            return original.clone();
        };
        self.target
            .get(self.outer + inner)
            .map_or_else(|| original.clone(), |mapped| Ty::Parameter(mapped.clone()))
    }

    fn map_all(&self, items: &[Ty]) -> Box<[Ty]> {
        items.iter().map(|item| self.map(item)).collect()
    }
}

/// Inserts `value` into a sorted slice without duplicates, returning whether it was added.
pub(crate) fn insert_sorted(values: &mut Vec<usize>, value: usize) -> bool {
    match values.binary_search(&value) {
        Ok(_) => false,
        Err(index) => {
            values.insert(index, value);
            true
        }
    }
}

/// The direct elements of a `Ty::Row`, or a single-element slice otherwise.
pub(crate) fn parts(row: &Ty) -> &[Ty] {
    if let Ty::Row(effects) = row {
        effects
    } else {
        slice::from_ref(row)
    }
}

/// Whether `ty` is a row or row parameter containing the parameter `name`.
pub(crate) fn has_param(ty: &Ty, name: &str) -> bool {
    match ty {
        Ty::Parameter(parameter) => parameter == name,
        Ty::Row(effects) => effects.iter().any(|effect| has_param(effect, name)),
        Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Named { .. }
        | Ty::Array(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function { .. }
        | Ty::Effect { .. } => false,
    }
}

/// Substitutes `parameters` with `arguments` throughout `ty`.
pub(crate) fn substitute(ty: &Ty, parameters: &[String], arguments: &[Ty]) -> Ty {
    substitute_with(ty, parameters, arguments, &|_, _| None)
}

/// Substitutes `parameters` with `arguments` throughout `ty`. An associated type of a parameter
/// becomes that of the parameter that it stands for, or what `chosen` knows for the parameter at
/// that position (TYP-34). Otherwise it stays as it is, which only matches by the effect.
pub(crate) fn substitute_with<F>(ty: &Ty, parameters: &[String], arguments: &[Ty], chosen: &F) -> Ty
where
    F: Fn(&Associated, usize) -> Option<Ty>,
{
    let all = |items: &[Ty]| -> Box<[Ty]> {
        items
            .iter()
            .map(|item| substitute_with(item, parameters, arguments, chosen))
            .collect()
    };
    let one = |item: &Ty| Box::new(substitute_with(item, parameters, arguments, chosen));
    match ty {
        Ty::Parameter(name) => parameters
            .iter()
            .position(|parameter| parameter == name)
            .and_then(|position| arguments.get(position))
            .cloned()
            .unwrap_or_else(|| ty.clone()),
        Ty::Associated(associated) => {
            associate(associated, parameters, arguments, chosen).unwrap_or_else(|| ty.clone())
        }
        Ty::Named {
            id,
            name,
            arguments: inner,
        } => Ty::Named {
            id: *id,
            name: name.clone(),
            arguments: all(inner),
        },
        Ty::Effect {
            id,
            name,
            arguments: inner,
        } => Ty::Effect {
            id: *id,
            name: name.clone(),
            arguments: all(inner),
        },
        Ty::Array(element) => Ty::Array(one(element)),
        Ty::Tuple(items) => Ty::Tuple(all(items)),
        Ty::Row(items) => Ty::Row(all(items)),
        Ty::Function {
            parameters: inputs,
            result,
            effects,
        } => Ty::Function {
            parameters: all(inputs),
            result: one(result),
            effects: one(effects),
        },
        Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::String | Ty::Unit | Ty::Never => {
            ty.clone()
        }
    }
}

/// What `associated` is at a use where `parameters` stand for `arguments`, if that is known.
fn associate<F>(
    associated: &Associated,
    parameters: &[String],
    arguments: &[Ty],
    chosen: &F,
) -> Option<Ty>
where
    F: Fn(&Associated, usize) -> Option<Ty>,
{
    let position = parameters.iter().position(|name| *name == associated.of)?;
    if let Ty::Parameter(name) = arguments.get(position)? {
        return Some(Ty::Associated(Associated {
            of: name.clone(),
            ..associated.clone()
        }));
    }
    chosen(associated, position)
}

/// Whether two types can refer to the same runtime effect, treating unnormalized `Self` and
/// associated types conservatively as wildcards.
pub(crate) fn ty_matches(left: &Ty, right: &Ty) -> bool {
    if left == right || is_wildcard(left) || is_wildcard(right) {
        return true;
    }
    if let (
        Ty::Named {
            id: a,
            arguments: args_a,
            ..
        },
        Ty::Named {
            id: b,
            arguments: args_b,
            ..
        },
    )
    | (
        Ty::Effect {
            id: a,
            arguments: args_a,
            ..
        },
        Ty::Effect {
            id: b,
            arguments: args_b,
            ..
        },
    ) = (left, right)
    {
        return a == b && all_match(args_a, args_b);
    }
    if let (Ty::Array(a), Ty::Array(b)) = (left, right) {
        return ty_matches(a, b);
    }
    if let (Ty::Tuple(a), Ty::Tuple(b)) | (Ty::Row(a), Ty::Row(b)) = (left, right) {
        return all_match(a, b);
    }
    if let (
        Ty::Function {
            parameters: p_a,
            result: r_a,
            effects: e_a,
        },
        Ty::Function {
            parameters: p_b,
            result: r_b,
            effects: e_b,
        },
    ) = (left, right)
    {
        return all_match(p_a, p_b) && ty_matches(r_a, r_b) && ty_matches(e_a, e_b);
    }
    false
}

fn is_wildcard(ty: &Ty) -> bool {
    matches!(ty, Ty::Associated(_)) || matches!(ty, Ty::Parameter(name) if name == "Self")
}

fn all_match(left: &[Ty], right: &[Ty]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(first, second)| ty_matches(first, second))
}
