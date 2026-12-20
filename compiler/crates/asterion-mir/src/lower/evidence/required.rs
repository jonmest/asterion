//! The evidence of required traits: where the object of a required trait sits in the object of
//! the trait that requires it (TYP-36).

use asterion_core::{Evidence, Trait};
use asterion_span::ItemId;

use crate::lower::context::Context;
use crate::lower::evidence::objects;
use crate::lower::evidence::objects::Arguments;
use crate::lower::types::{self};
use crate::problem::{Feature, Lowered, Problem};

impl<'core> Context<'core> {
    /// The trait of a function of a trait, and the position of the function in it.
    pub(crate) fn member(&self, function: ItemId) -> Lowered<(&'core Trait, usize)> {
        for declared in &self.core.traits {
            let position = declared
                .functions
                .iter()
                .position(|wanted| wanted.id == function);
            if let Some(position) = position {
                return Ok((declared, position));
            }
        }
        Err(Problem::Broken("a function of a trait that does not exist"))
    }

    /// The position of the object of `required` in an object of `of`, which requires it.
    pub(super) fn required_field(&self, of: ItemId, required: ItemId) -> Lowered<u32> {
        let declared = self.traited(of)?;
        let position = declared
            .required
            .iter()
            .position(|other| *other == required);
        let position = position.ok_or(Problem::Broken("a trait that is not required"))?;
        u32::try_from(declared.functions.len() + position).map_err(|_| objects::many())
    }

    /// Evidence inside of an implementation, with what the implementation got put in.
    pub(super) fn resolve(
        &self,
        evidence: &Evidence,
        implementation: ItemId,
        arguments: &Arguments<'_>,
    ) -> Lowered<Evidence> {
        let names = &self.implementation(implementation)?.type_parameters;
        match evidence {
            Evidence::Parameter { position, path } => {
                let start = arguments.evidence.get(*position).cloned();
                let mut found = start.ok_or(Problem::Broken("evidence without an argument"))?;
                for next in path {
                    found = self.required_of(&found, *next)?;
                }
                Ok(found)
            }
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => {
                let types = types
                    .iter()
                    .map(|ty| types::substitute(ty, names, arguments.types));
                let mut inner = Vec::new();
                for need in evidence {
                    inner.push(self.resolve(need, implementation, arguments)?);
                }
                Ok(Evidence::Implementation {
                    id: *id,
                    types: types.collect(),
                    evidence: inner.into(),
                })
            }
            Evidence::Own => Err(Problem::NotYet(Feature::RequiredTrait)),
        }
    }

    /// The evidence for a trait that the trait of other evidence requires.
    pub(crate) fn required_of(&self, evidence: &Evidence, required: ItemId) -> Lowered<Evidence> {
        match evidence {
            Evidence::Parameter { position, path } => {
                let mut path = path.to_vec();
                path.push(required);
                Ok(Evidence::Parameter {
                    position: *position,
                    path: path.into(),
                })
            }
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => {
                let all = &self.implementation(*id)?.required;
                let found = all.iter().find(|other| other.of == required);
                let found = found.ok_or(Problem::Broken("a trait that is not required"))?;
                self.resolve(&found.evidence, *id, &Arguments { types, evidence })
            }
            Evidence::Own => Err(Problem::NotYet(Feature::RequiredTrait)),
        }
    }
}
