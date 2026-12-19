//! The types that declarations name, in Core, for targets that lay out values in memory.

use asterion_check::{Context, DeclaredKind, FieldType, OperationType, VariantType};
use asterion_core::{Declared, Definition, EffectDeclaration, FunctionType, TypeDeclaration};
use asterion_diag::{Diagnostics, Location, ice};
use asterion_resolve::Generic;
use asterion_span::{ItemId, NodeId};

use crate::code::types::Translation;
use crate::project::{Project, Resolved};

/// Adds the types that a declaration names to `declared`. A problem means that they cannot be in
/// Core, which is a mistake of the compiler.
pub(crate) fn add(
    project: &Project<'_>,
    declaration: &Resolved<'_>,
    context: &Context<'_>,
    declared: &mut Declared,
) -> Result<(), Diagnostics> {
    let (id, signature) = (declaration.item, declaration.signature);
    let Some(found) = asterion_check::declared_types(id, signature, context) else {
        return Ok(());
    };
    let translation = Translation {
        project,
        context,
        generics: &found.generics,
        needs: &found.needs,
        types: &found.types,
    };
    let type_parameters = names(project, &signature.generics);
    let problem = || not_in_core(project, id);
    let definition = match &found.kind {
        DeclaredKind::Function(function) => {
            declared.functions.push(FunctionType {
                id,
                type_parameters,
                parameters: translation.all(&function.parameters).ok_or_else(problem)?,
                result: translation.ty(function.result).ok_or_else(problem)?,
            });
            return Ok(());
        }
        DeclaredKind::Effect(operations) => {
            let operations = operations.iter().map(|one| operation(&translation, one));
            declared.effects.push(EffectDeclaration {
                id,
                name: project.text(id.name),
                type_parameters,
                operations: operations.collect::<Option<_>>().ok_or_else(problem)?,
            });
            return Ok(());
        }
        DeclaredKind::Record(all) => fields(&translation, all).map(Definition::Record),
        DeclaredKind::Sum(variants) => {
            let variants = variants.iter().map(|one| variant(&translation, one));
            variants.collect::<Option<_>>().map(Definition::Sum)
        }
        DeclaredKind::Wrapper(ty) => translation.ty(*ty).map(Definition::Wrapper),
    };
    declared.types.push(TypeDeclaration {
        id,
        name: project.text(id.name),
        type_parameters,
        definition: definition.ok_or_else(problem)?,
    });
    Ok(())
}

/// The names of type parameters, as [`asterion_core::Ty::Parameter`] has them.
fn names(project: &Project<'_>, generics: &[Generic]) -> Vec<String> {
    let names = generics.iter().map(|generic| project.text(generic.name));
    names.collect()
}

fn fields(
    translation: &Translation<'_, '_>,
    fields: &[FieldType],
) -> Option<Box<[asterion_core::FieldType]>> {
    let fields = fields.iter().map(|field| {
        Some(asterion_core::FieldType {
            name: translation.project.text(field.name),
            ty: translation.ty(field.ty)?,
        })
    });
    fields.collect()
}

fn variant(
    translation: &Translation<'_, '_>,
    variant: &VariantType,
) -> Option<asterion_core::VariantType> {
    Some(asterion_core::VariantType {
        name: translation.project.text(variant.name),
        fields: fields(translation, &variant.fields)?,
    })
}

// [EFF-02]
fn operation(
    translation: &Translation<'_, '_>,
    operation: &OperationType,
) -> Option<asterion_core::OperationType> {
    let project = translation.project;
    let own = operation.type_parameters.iter();
    Some(asterion_core::OperationType {
        name: project.text(operation.name),
        type_parameters: own.map(|name| project.text(*name)).collect(),
        parameters: translation.all(&operation.function.parameters)?,
        result: translation.ty(operation.function.result)?,
        failure: match operation.failure {
            Some(error) => Some(translation.ty(error)?),
            None => None,
        },
    })
}

/// Reports a declaration whose types cannot be in Core, which is a mistake of the compiler.
fn not_in_core(project: &Project<'_>, id: ItemId) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let node = project.item(id).map_or(NodeId::ROOT, |item| item.name);
    let place = Location::node(id, node);
    let _error = ice!(
        diagnostics,
        place,
        "the types of a declaration are not in Core"
    );
    diagnostics
}
