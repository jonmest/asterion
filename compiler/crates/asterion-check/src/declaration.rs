//! Checks the signatures of declarations.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{
    Bound, FunctionSignature, Generic, ItemKind, Operation, ParamId, Payload, Signature,
    SignatureKind, TypeDefinition, TypeId,
};
use asterion_span::{ItemId, NodeId};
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
    if context.is_member(item) {
        return diagnostics;
    }
    if let Some((rule, what)) = unsupported(item, signature, context) {
        let place = context.name_of(item);
        diagnostics.error(Report::new(rule, place, written::not_supported(what)));
        return diagnostics;
    }
    for (position, generic) in signature.generics.iter().enumerate() {
        let is_row = written::is_row(signature, ParamId::new(position));
        let mut problem = problem_of_generic(generic, context);
        if problem.is_none() && !is_row {
            problem = bound_of_type(generic, context);
        }
        if let Some((node, rule, message)) = problem {
            diagnostics.error(Report::new(rule, Location::node(item, node), message));
        }
    }
    let mut types = Types::default();
    let arguments = checker::own_parameters(signature, &mut types);
    let source = Source::new(&signature.types, &arguments);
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
    if let SignatureKind::Effect(operations) = &signature.kind {
        for operation in operations {
            written.row(&operation.function.effects, source, operation.node);
        }
        for operation in operations {
            check_operation(item, operation, context, &mut diagnostics);
        }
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
    if let SignatureKind::Effect(_) = &signature.kind {
        let is_unsupported = written::has_row_parameters(signature);
        return is_unsupported.then_some((SpecRule::EFF_38, written::EFFECT_PARAMETERS));
    }
    match context.program().item(item)?.kind {
        ItemKind::ExternFunction if !context.is_prelude() => {
            Some((SpecRule::FFI_01, "`extern` is"))
        }
        ItemKind::Trait if !context.is_prelude() => Some((SpecRule::TYP_19, "traits are")),
        ItemKind::Impl => Some((SpecRule::TYP_21, "implementations are")),
        ItemKind::EffectAlias => Some((SpecRule::EFF_37, written::EFFECT_NAMES)),
        ItemKind::Function
        | ItemKind::ExternFunction
        | ItemKind::TraitFunction
        | ItemKind::ImplFunction
        | ItemKind::Trait
        | ItemKind::Effect(_)
        | ItemKind::Const
        | ItemKind::Type(..)
        | ItemKind::Test => None,
    }
}

/// An operation can fail, but has no other effects (EFF-44).
fn check_operation(
    item: ItemId,
    operation: &Operation,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    let row = &operation.function.effects;
    let mut effects = row.effects.iter();
    let other = effects.find(|effect| context.fail() != Some(effect.effect));
    let node = match (other, row.variable) {
        (Some(effect), _) => effect.node,
        (None, Some(_)) => operation.node,
        (None, None) => return,
    };
    let message = "an operation can have only the effect `Fail`";
    let report = Report::new(SpecRule::EFF_44, Location::node(item, node), message);
    diagnostics.error(report.note("what it needs to do its work belongs to its handler"));
}

/// What is not supported yet about a type parameter. `NoFail` is the only bound that is.
fn problem_of_generic(
    generic: &Generic,
    context: &Context<'_>,
) -> Option<(NodeId, SpecRule, String)> {
    if generic.is_once {
        let message = written::not_supported("`once` is");
        return Some((generic.node, SpecRule::MODE_01, message));
    }
    let is_unsupported = |bound: &&Bound| {
        bound.of.is_ok() && (!context.is_no_fail(bound) || !bound.bindings.is_empty())
    };
    let bound = generic.bounds.iter().find(is_unsupported)?;
    let message = written::not_supported("bounds are");
    Some((bound.node, SpecRule::TYP_20, message))
}

/// `NoFail` after a type parameter that does not stand for effects (EFF-45).
fn bound_of_type(generic: &Generic, context: &Context<'_>) -> Option<(NodeId, SpecRule, String)> {
    let mut bounds = generic.bounds.iter();
    let bound = bounds.find(|bound| context.is_no_fail(bound))?;
    let name = context.text(generic.name);
    let message = format!("`NoFail` is only for effects, but `{name}` stands for a type");
    Some((bound.node, SpecRule::EFF_45, message))
}

/// The types that a declaration mentions directly.
pub(crate) fn types_in(kind: &SignatureKind) -> Vec<TypeId> {
    match kind {
        SignatureKind::Function(function) => types_of(function).collect(),
        SignatureKind::Effect(operations) => {
            let functions = operations.iter().map(|operation| &operation.function);
            functions.flat_map(types_of).collect()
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
        SignatureKind::Trait(_)
        | SignatureKind::Impl(_)
        | SignatureKind::Test
        | SignatureKind::Unsupported => Vec::new(),
    }
}

fn types_of(function: &FunctionSignature) -> impl Iterator<Item = TypeId> {
    let parameters = function.parameters.iter().map(|parameter| parameter.ty);
    parameters.chain([function.result])
}
