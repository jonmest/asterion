//! Traits and implementations.

use asterion_check::{Contents, Context, Need};
use asterion_core::{Evidence, Implementation, Member, Required, Trait, TraitFunction, Used};
use asterion_resolve::Signature;
use asterion_span::ItemId;

use crate::code::types::Translation;
use crate::project::Project;

/// What type parameters have to implement, in Core.
pub(crate) fn needs(needs: &[Need]) -> Vec<asterion_core::Need> {
    let needs = needs.iter().map(|need| asterion_core::Need {
        parameter: need.parameter,
        of: need.of,
    });
    needs.collect()
}

/// A trait in Core. Its functions with a body are there like all others.
pub(crate) fn declared(
    project: &Project<'_>,
    id: ItemId,
    declared: &asterion_resolve::Trait,
    context: &Context<'_>,
) -> Trait {
    let functions = declared.members.iter().filter_map(|member| {
        let signature = (context.signatures)(member.item)?;
        Some(TraitFunction {
            id: member.item,
            needs: needs(&asterion_check::needs(member.item, signature, context)),
        })
    });
    Trait {
        id,
        name: project.text(id.name),
        functions: functions.collect(),
    }
}

/// An implementation in Core. Returns `None` if there is a mistake in it.
pub(crate) fn implementation(
    project: &Project<'_>,
    id: ItemId,
    signature: &Signature,
    context: &Context<'_>,
) -> Option<Implementation> {
    let Contents {
        types,
        functions,
        required,
    } = asterion_check::contents(id, context)?;
    let own_needs = asterion_check::needs(id, signature, context);
    let translation = Translation {
        project,
        context,
        generics: &signature.generics,
        needs: &own_needs,
        types: &types,
    };
    let passed_on = (0..own_needs.len()).map(|position| Evidence::Parameter {
        position,
        path: Box::default(),
    });
    let passed_on: Box<[_]> = passed_on.collect();
    let functions = functions.iter().map(|part| {
        let is_own = part.item != part.wanted;
        Some(Member {
            name: project.text(part.name),
            wanted: part.wanted,
            used: Used {
                function: part.item,
                types: translation.all(&part.arguments)?,
                evidence: if is_own {
                    passed_on.clone()
                } else {
                    [Evidence::Own].into()
                },
                member: None,
            },
        })
    });
    let required = required.iter().map(|required| {
        Some(Required {
            of: required.of,
            evidence: translation.evidence(&required.evidence)?,
        })
    });
    let names = signature.generics.iter();
    Some(Implementation {
        id,
        name: project.text(id.name),
        type_parameters: names.map(|generic| project.text(generic.name)).collect(),
        needs: needs(&own_needs),
        functions: functions.collect::<Option<_>>()?,
        required: required.collect::<Option<_>>()?,
    })
}
