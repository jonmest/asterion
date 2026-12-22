//! Traits and implementations.

use asterion_check::{Chosen, Contents, Context, Effects, Need, Source};
use asterion_core::{
    ChosenType, Evidence, Implementation, Member, Required, Trait, TraitFunction, Ty, Used,
};
use asterion_diag::Diagnostics;
use asterion_resolve::{Signature, SignatureKind};
use asterion_span::ItemId;

use crate::code::scans::unsupported;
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
    let mut required = Vec::new();
    let bounds = declared.required.iter().filter_map(|bound| bound.of.ok());
    for of in bounds {
        if !required.contains(&of) {
            required.push(of);
        }
    }
    Ok(Trait {
        id,
        name: project.text(id.name),
        functions,
        required,
        types: declared
            .types
            .iter()
            .map(|chosen| project.text(chosen.name))
            .collect(),
    })
}

fn wanted(
    project: &Project<'_>,
    id: ItemId,
    context: &Context<'_>,
) -> Result<TraitFunction, Diagnostics> {
    let signature = (context.signatures)(id);
    let signature = signature.ok_or_else(|| unsupported::outside(project, id))?;
    let effects = asterion_check::effects(id, signature, context);
    let Effects { types, row } = effects.ok_or_else(|| unsupported::outside(project, id))?;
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
        effects: effects.ok_or_else(|| unsupported::outside(project, id))?,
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
    let contents = contents.ok_or_else(|| unsupported::outside(project, id))?;
    let found = with_contents(project, id, signature, context, &contents);
    found.ok_or_else(|| unsupported::outside(project, id))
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
        target,
        chosen,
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
    let parameters = signature.generics.iter();
    let parameters = parameters.map(|generic| Ty::Parameter(project.text(generic.name)));
    let parameters: Box<[_]> = parameters.collect();
    let functions = functions.iter().map(|part| {
        let used = match &part.source {
            Source::Own(own) => Used {
                function: *own,
                types: parameters.clone(),
                evidence: passed_on.clone(),
                member: None,
            },
            Source::Trait => Used {
                function: part.wanted,
                types: [translation.ty(*target)?].into(),
                evidence: [Evidence::Own].into(),
                member: None,
            },
            Source::Inside(called) => translation.called(called)?,
        };
        Some(Member {
            name: project.text(part.name),
            wanted: part.wanted,
            used,
        })
    });
    let names = signature.generics.iter();
    let SignatureKind::Impl(declared) = &signature.kind else {
        return None;
    };
    Some(Implementation {
        id,
        name: project.text(id.name),
        of: declared.of.ok()?,
        target: translation.ty(*target)?,
        type_parameters: names.map(|generic| project.text(generic.name)).collect(),
        needs: needs(&own_needs),
        types: chosen_types(chosen, &translation)?,
        functions: functions.collect::<Option<_>>()?,
        required: required_traits(required, &translation)?,
    })
}

// [TYP-34]
fn chosen_types(all: &[Chosen], translation: &Translation<'_, '_>) -> Option<Vec<ChosenType>> {
    let types = all.iter().map(|chosen| {
        Some(ChosenType {
            name: translation.project.text(chosen.name),
            ty: translation.ty(chosen.ty)?,
        })
    });
    types.collect()
}

// [TYP-36]
fn required_traits(
    all: &[asterion_check::Required],
    translation: &Translation<'_, '_>,
) -> Option<Vec<Required>> {
    let required = all.iter().map(|required| {
        Some(Required {
            of: required.of,
            evidence: translation.evidence(&required.evidence)?,
        })
    });
    required.collect()
}
