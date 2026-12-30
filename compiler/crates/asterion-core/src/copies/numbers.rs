//! Functions with bounds, such as `fn total[I: Iter[Item = T], T: Zero](items: I) -> T`, made for the
//! types of numbers that calls use them with (TYP-84). A function with a body in a trait is one of them if
//! it has bounds of its own, as `sum` of `Iter` (TYP-104).

use asterion_span::ItemId;

use crate::copies::made::{Code, Copies};
use crate::copies::within::{Outside, Within};
use crate::traits::{Evidence, Need, Used};
use crate::tree::Function;
use crate::ty::{FunctionType, Ty};

/// A function with bounds, and what the type parameters with bounds stand for.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Key {
    function: ItemId,
    types: Box<[Ty]>,
}

impl Copies<'_> {
    /// The copy for these types of a function with bounds. `None` if the call does not know all
    /// types with bounds, or if there is nothing in the function that a copy would do faster.
    pub(super) fn for_numbers(&mut self, used: &Used) -> Option<Used> {
        if used.member.is_some() {
            return None;
        }
        let of_trait = self.written.of_traits.get(&used.function);
        let code = *(of_trait.or_else(|| self.written.bounded.get(&used.function)))?;
        let needs = &code.function.needs;
        if needs.len() != used.evidence.len() || !used.evidence.iter().all(is_known) {
            return None;
        }
        // What only asks that the type has the trait is made for each implementation (TYP-70).
        let own = needs.get(usize::from(of_trait.is_some())..)?;
        let mut worth = own.iter();
        if !worth.any(|need| self.is_worth_it(*need, &used.types)) {
            return None;
        }

        let parts = Parameters::of(code.function);
        let of = |positions: &[usize]| -> Option<Box<[Ty]>> {
            let types = positions.iter().map(|at| used.types.get(*at).cloned());
            types.collect()
        };
        let key = Key {
            function: used.function,
            types: of(&parts.known).filter(|types| types.iter().all(is_whole))?,
        };
        let function = if let Some(made) = self.for_numbers.get(&key) {
            (*made)?
        } else {
            let made = self.made_for(code, &parts, &key.types, &used.evidence);
            let id = made.as_ref().map(|(function, _)| function.id);
            self.for_numbers.insert(key, id);
            let (function, ty) = made?;
            self.left.push_back(function);
            self.types.push(ty);
            id?
        };
        Some(Used {
            function,
            types: of(&parts.left)?,
            evidence: Box::default(),
            member: None,
        })
    }

    /// Whether a type and a bound make a copy faster: a calculation with numbers is one step
    /// instead of a call through the evidence, and a loop through a value of a known type asks no
    /// evidence for each element.
    fn is_worth_it(&self, need: Need, types: &[Ty]) -> bool {
        let is_number = matches!(
            types.get(need.parameter),
            Some(Ty::Integer(_) | Ty::Float(_))
        );
        Some(need.of) == self.known.iter || is_number && self.known.calculating.contains(&need.of)
    }

    fn made_for(
        &self,
        code: Code<'_>,
        parts: &Parameters,
        types: &[Ty],
        evidence: &[Evidence],
    ) -> Option<(Function, FunctionType)> {
        let Code { function, ty } = code;
        let known = Parameters::names(function, &parts.known);
        let left = Parameters::names(function, &parts.left);
        let within = Within {
            names: &known,
            types,
            needs: &function.needs,
            evidence,
            more: -isize::try_from(evidence.len()).ok()?,
            outside: Some(Outside {
                names: &left,
                needs: &[],
            }),
            ..Within::nothing(self.all)
        };
        let mut id = function.id;
        id.earlier_duplicates = self.next_number()?;
        let copy = Function {
            id,
            name: function.name.clone(),
            type_parameters: left.clone(),
            outer: (parts.left.iter())
                .filter(|at| **at < function.outer)
                .count(),
            needs: Vec::new(),
            fixed: within.fixed(&function.fixed)?,
            body: within.body(&function.body)?,
        };
        let ty = FunctionType {
            id,
            parameters: within.types(&ty.parameters)?,
            result: within.ty(&ty.result)?,
            type_parameters: left,
        };
        Some((copy, ty))
    }
}

/// The type parameters of a function with bounds, as positions.
struct Parameters {
    /// Those with bounds, and those that a bound fixes, as `T` in `I: Iter[Item = T]`.
    known: Vec<usize>,
    /// The others, which a copy still has.
    left: Vec<usize>,
}

impl Parameters {
    fn of(function: &Function) -> Self {
        let is_fixed = |name: &str| function.fixed.iter().any(|fixed| names(&fixed.ty, name));
        let all = function.type_parameters.iter().enumerate();
        let (known, left): (Vec<_>, Vec<_>) = all.partition(|(position, name)| {
            let mut needs = function.needs.iter();
            needs.any(|need| need.parameter == *position) || is_fixed(name)
        });
        let positions = |all: Vec<(usize, &String)>| all.into_iter().map(|(at, _)| at).collect();
        Self {
            known: positions(known),
            left: positions(left),
        }
    }

    fn names(function: &Function, positions: &[usize]) -> Vec<String> {
        let names = positions
            .iter()
            .filter_map(|at| function.type_parameters.get(*at));
        names.cloned().collect()
    }
}

/// Whether a type names a type parameter.
fn names(ty: &Ty, name: &str) -> bool {
    matches!(ty, Ty::Parameter(other) if other == name) || ty.parts().any(|part| names(part, name))
}

/// Whether evidence says all there is to say, and nothing that only a caller knows.
fn is_known(evidence: &Evidence) -> bool {
    match evidence {
        Evidence::Implementation {
            types, evidence, ..
        } => types.iter().all(is_whole) && evidence.iter().all(is_known),
        Evidence::Parameter { .. } | Evidence::Own => false,
    }
}

/// Whether a type has no type parameter in it.
fn is_whole(ty: &Ty) -> bool {
    !matches!(ty, Ty::Parameter(_) | Ty::Associated(_)) && ty.parts().all(is_whole)
}
