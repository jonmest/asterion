//! Traits and implementations.

use asterion_check::{Contents, Context, Effects, Need, TyId, Types};
use asterion_core::{Evidence, Implementation, Member, Required, Trait, TraitFunction, Used};
use asterion_diag::Diagnostics;
use asterion_resolve::Signature;
use asterion_span::ItemId;

use crate::code::types::Translation;
use crate::code::unsupported;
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
) -> Result<Trait, Vec<Diagnostics>> {
    let mut functions = Vec::new();
    let mut problems = Vec::new();
    for member in &declared.members {
        match wanted(project, member.item, context) {
            Ok(function) => functions.push(function),
            Err(more) => problems.push(more),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(Trait {
        id,
        name: project.text(id.name),
        functions,
    })
}

fn wanted(
    project: &Project<'_>,
    id: ItemId,
    context: &Context<'_>,
) -> Result<TraitFunction, Diagnostics> {
    let types = Types::default();
    let signature = (context.signatures)(id);
    let signature = signature.ok_or_else(|| unsupported::outside(project, id, &types, &[]))?;
    let effects = asterion_check::effects(id, signature, context);
    let Effects { types, row } =
        effects.ok_or_else(|| unsupported::outside(project, id, &types, &[]))?;
    let own_needs = asterion_check::needs(id, signature, context);
    let translation = Translation {
        project,
        context,
        generics: &signature.generics,
        needs: &own_needs,
        types: &types,
    };
    let effects = translation.ty(row);
    let names = signature.generics.iter();
    Ok(TraitFunction {
        id,
        type_parameters: names.map(|generic| project.text(generic.name)).collect(),
        effects: effects.ok_or_else(|| unsupported::outside(project, id, &types, &[row]))?,
        needs: needs(&own_needs),
    })
}

/// An implementation in Core.
pub(crate) fn implementation(
    project: &Project<'_>,
    id: ItemId,
    signature: &Signature,
    context: &Context<'_>,
) -> Result<Implementation, Diagnostics> {
    let contents = asterion_check::contents(id, context);
    let contents =
        contents.ok_or_else(|| unsupported::outside(project, id, &Types::default(), &[]))?;
    let found = with_contents(project, id, signature, context, &contents);
    found.ok_or_else(|| {
        let functions = contents.functions.iter();
        let mut all: Vec<_> = functions
            .flat_map(|part| &part.arguments)
            .copied()
            .collect();
        for required in &contents.required {
            add_types(&required.evidence, &mut all);
        }
        unsupported::outside(project, id, &contents.types, &all)
    })
}

fn add_types(evidence: &asterion_check::Evidence, all: &mut Vec<TyId>) {
    if let asterion_check::Evidence::Implementation {
        arguments,
        evidence,
        ..
    } = evidence
    {
        all.extend(arguments);
        for evidence in evidence {
            add_types(evidence, all);
        }
    }
}

/// Returns `None` if there are types in it that Core does not have.
fn with_contents(
    project: &Project<'_>,
    id: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    contents: &Contents,
) -> Option<Implementation> {
    let Contents {
        types,
        functions,
        required,
    } = contents;
    let own_needs = asterion_check::needs(id, signature, context);
    let translation = Translation {
        project,
        context,
        generics: &signature.generics,
        needs: &own_needs,
        types,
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
