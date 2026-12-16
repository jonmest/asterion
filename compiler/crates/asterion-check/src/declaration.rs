//! Checks the signatures of declarations.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{
    Generic, ItemKind, Payload, Signature, SignatureKind, TypeDefinition, TypeId,
};
use asterion_span::{Anchor, ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker;
use crate::context::Context;
use crate::types::ty::Types;
use crate::types::written;
use crate::types::written::{Source, Written};

/// Checks the types in the signature of a declaration.
#[must_use]
pub fn check_signature(item: ItemId, signature: &Signature, context: &Context<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    if let Some((rule, what)) = unsupported(item, signature, context) {
        let place = context.name_of(item);
        diagnostics.error(Report::new(rule, place, written::not_supported(what)));
        return diagnostics;
    }
    for generic in &signature.generics {
        check_generic(item, generic, &mut diagnostics);
    }
    let mut types = Types::default();
    let arguments = checker::own_parameters(signature, &mut types);
    let source = Source {
        written: &signature.types,
        arguments: &arguments,
    };
    let mut written = Written::new(*context, item, &mut types, &mut diagnostics);
    if let SignatureKind::Type(TypeDefinition::Alias(target), _) = &signature.kind {
        written.alias(*target, source);
    } else {
        for ty in types_in(&signature.kind) {
            written.ty(ty, source);
        }
    }
    if let SignatureKind::Function(function) = &signature.kind {
        written.row(&function.effects, source, NodeId::ROOT);
    }
    diagnostics
}

/// The part of the language that the declaration needs and that is not supported yet (PAT-17).
fn unsupported(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
) -> Option<(SpecRule, &'static str)> {
    if let SignatureKind::Type(_, derived) = &signature.kind {
        if written::has_row_parameters(signature) {
            return Some((SpecRule::EFF_38, written::ROW_PARAMETERS));
        }
        return (!derived.is_empty()).then_some((SpecRule::TYP_24, "`deriving` is"));
    }
    match context.program().item(item)?.kind {
        ItemKind::ExternFunction if !context.is_prelude() => {
            Some((SpecRule::FFI_01, "`extern` is"))
        }
        ItemKind::Trait => Some((SpecRule::TYP_19, "traits are")),
        ItemKind::Impl => Some((SpecRule::TYP_21, "implementations are")),
        ItemKind::Effect(_) | ItemKind::EffectAlias if !context.is_prelude() => {
            Some((SpecRule::EFF_01, "effects other than `Fail` are"))
        }
        ItemKind::Function
        | ItemKind::ExternFunction
        | ItemKind::Effect(_)
        | ItemKind::EffectAlias
        | ItemKind::Const
        | ItemKind::Type(..)
        | ItemKind::Test => None,
    }
}

fn check_generic(item: ItemId, generic: &Generic, diagnostics: &mut Diagnostics) {
    let problem = if generic.is_once {
        Some((generic.node, SpecRule::MODE_01, "`once` is"))
    } else {
        let bound = generic.bounds.iter().find(|bound| bound.of.is_ok());
        bound.map(|bound| (bound.node, SpecRule::TYP_20, "bounds are"))
    };
    if let Some((node, rule, what)) = problem {
        let place = Location::Node(Anchor { item, node });
        diagnostics.error(Report::new(rule, place, written::not_supported(what)));
    }
}

/// The types that a declaration mentions directly.
pub(crate) fn types_in(kind: &SignatureKind) -> Vec<TypeId> {
    match kind {
        SignatureKind::Function(function) => {
            let parameters = function.parameters.iter().map(|parameter| parameter.ty);
            parameters.chain([function.result]).collect()
        }
        SignatureKind::Type(definition, _) => match definition {
            TypeDefinition::Record(fields) => fields.iter().map(|field| field.ty).collect(),
            TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => vec![*ty],
            TypeDefinition::Sum(variants) => {
                let mut types = Vec::new();
                for variant in variants {
                    match &variant.payload {
                        Payload::Nothing => {}
                        Payload::Positional(parts) => types.extend(parts),
                        Payload::Labeled(fields) => {
                            types.extend(fields.iter().map(|field| field.ty));
                        }
                    }
                }
                types
            }
        },
        SignatureKind::Const(ty) => vec![*ty],
        SignatureKind::Test | SignatureKind::Unsupported => Vec::new(),
    }
}
