//! Checks the signatures of declarations.

use std::mem;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{
    Binding, Bound, Derived, Enclosing, FunctionSignature, Generic, ItemKind, Operation, ParamId,
    Payload, Signature, SignatureKind, TypeDefinition, TypeId,
};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker;
use crate::code::effects::generics;
use crate::context::Context;
use crate::program::foreign;
use crate::traits::calls::Within;
use crate::traits::evidence::remote;
use crate::traits::{bounds, declared, functions, implementations, named, required};
use crate::types::parameters;
use crate::types::ty::{self, Ty, TyId, Types};
use crate::types::unify::Unifier;
use crate::types::written;
use crate::types::written::{Source, Written};

/// Checks the types in the signature of a declaration.
#[must_use]
pub fn check_signature(item: ItemId, signature: &Signature, context: &Context<'_>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    let enclosing = signature.enclosing;
    if enclosing.is_some_and(|enclosing| functions::is_in_broken_implementation(enclosing, context))
    {
        return diagnostics;
    }
    if is_derived_from_mistake(item, signature, context) {
        return diagnostics;
    }
    if let Some(report) = effect_with_row(item, signature, context) {
        diagnostics.error(report);
        return diagnostics;
    }
    if let Some(report) = not_allowed(item, signature, context) {
        diagnostics.error(report);
        return diagnostics;
    }
    check_generics(item, signature, context, &mut diagnostics);
    check_written(item, signature, context, &mut diagnostics);
    match &signature.kind {
        SignatureKind::Function(_) => {
            functions::check(item, signature, context, &mut diagnostics);
            foreign::check(item, signature, context, &mut diagnostics);
        }
        SignatureKind::Effect(_) => check_operations(item, signature, context, &mut diagnostics),
        SignatureKind::Trait(declared) => {
            declared::check(item, declared, context, &mut diagnostics);
        }
        SignatureKind::Impl(implementation) => {
            implementations::check(item, signature, implementation, context, &mut diagnostics);
        }
        SignatureKind::EffectName(_)
        | SignatureKind::Type(..)
        | SignatureKind::Const(_)
        | SignatureKind::Test
        | SignatureKind::Unsupported => {}
    }
    diagnostics
}

/// Checks the types as they are written in a signature, and the bounds of the types and effects
/// that it names (TYP-20).
fn check_written(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    let mut unifier = Unifier::default();
    let arguments = own_parameters(item, signature, context, &mut unifier.types);
    let all = generics::all_generics(signature);
    let source = generics::source(signature, &all, &arguments);
    let mut written = Written::new(*context, item, &mut unifier.types, diagnostics);
    for binding in own_bindings(signature) {
        written.ty(binding.ty, source);
    }
    if let SignatureKind::Type(TypeDefinition::Alias(target), _) = &signature.kind {
        written.alias(*target, source);
    } else {
        check_types(&mut written, &signature.kind, source);
    }
    match &signature.kind {
        SignatureKind::Function(function) => {
            written.row(&function.effects, source, NodeId::ROOT);
        }
        SignatureKind::Effect(operations) => {
            for operation in operations {
                written.row(&operation.function.effects, source, operation.node);
            }
        }
        SignatureKind::EffectName(row) => {
            written.row(row, source, NodeId::ROOT);
        }
        SignatureKind::Trait(_)
        | SignatureKind::Impl(_)
        | SignatureKind::Type(..)
        | SignatureKind::Const(_)
        | SignatureKind::Test
        | SignatureKind::Unsupported => {}
    }
    let bounded = mem::take(&mut written.with_bounds);
    let with_all = generics::with_all_generics(signature, &all);
    let within = Within {
        signature: &with_all,
        clauses: &[],
    };
    for report in named::check(&bounded, item, within, &mut unifier, context) {
        diagnostics.error(report);
    }
}

/// The types that the bounds of a declaration fix, as in `Iter[Item = i32]`. The trait or
/// implementation around a function checks its own bounds.
fn own_bindings(signature: &Signature) -> Vec<&Binding> {
    let outer = signature
        .enclosing
        .map_or(0, |enclosing| enclosing.generics);
    let generics = signature.generics.iter().skip(outer);
    let mut bounds: Vec<&Bound> = generics.flat_map(|generic| &generic.bounds).collect();
    // The traits after the colon of a trait (TYP-36).
    if let SignatureKind::Trait(declared) = &signature.kind {
        bounds.extend(&declared.required);
    }
    bounds.iter().flat_map(|bound| &bound.bindings).collect()
}

/// The type parameters of a declaration as seen from inside, also those of the operations of an
/// effect (EFF-02).
pub(crate) fn own_parameters(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    types: &mut Types,
) -> Vec<TyId> {
    let mut arguments = checker::own_parameters(item, signature, context, types);
    let all = generics::all_generics(signature).len();
    for position in arguments.len()..all {
        let parameter = ParamId::new(position);
        let ty = types.add(Ty::Param(parameter));
        // This is reported in `check_operations`.
        let ty = if parameters::is_row_in(signature, parameter, context) {
            types.add(Ty::Row(ty::Row::sorted(vec![ty])))
        } else {
            ty
        };
        arguments.push(ty);
    }
    arguments
}

/// Whether the compiler wrote an implementation for a type or trait with a mistake, which has a
/// message already.
fn is_derived_from_mistake(item: ItemId, signature: &Signature, context: &Context<'_>) -> bool {
    let is_derived = context.program().item(item);
    let SignatureKind::Impl(implementation) = &signature.kind else {
        return false;
    };
    let generics = signature.generics.len();
    let itself = Enclosing { item, generics };
    is_derived.is_some_and(|item| item.is_derived)
        && (implementation.of.is_err() || functions::is_in_broken_implementation(itself, context))
}

/// Checks the bounds of type parameters.
fn check_generics(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    // The only type parameter of a trait is `Self`, and `declared` checks its bounds.
    if let SignatureKind::Trait(_) = signature.kind {
        return;
    }
    let enclosing = signature.enclosing;
    // The trait or implementation around a function checks its own type parameters.
    let outer = enclosing.map_or(0, |enclosing| enclosing.generics);
    let around = enclosing.and_then(|enclosing| context.implementation(enclosing.item));
    let is_in_implementation = around.is_some();
    let is_derived = context
        .program()
        .item(item)
        .is_some_and(|item| item.is_derived);
    for (position, generic) in signature.generics.iter().enumerate().skip(outer) {
        let parameter = ParamId::new(position);
        // The trait decides what an unused type parameter of an implementation stands for.
        let is_unused = is_in_implementation && !parameters::is_type(signature, parameter);
        let is_row = parameters::is_row_in(signature, parameter, context) || is_unused;
        let mut problem = problem_of_generic(generic, context);
        if problem.is_none() {
            let conflict = required::conflict(item, signature, &generic.bounds, parameter, context);
            problem = conflict.map(|(node, message)| (node, SpecRule::TYP_36, message));
        }
        if problem.is_none() && !is_row {
            problem = bound_of_type(generic, context);
        }
        // `deriving` puts the trait on every type parameter, and a row gets none (EFF-38).
        if problem.is_none() && parameters::is_row_in(signature, parameter, context) && !is_derived
        {
            problem = bound_of_effects(generic, context);
        }
        if let Some((node, rule, message)) = problem {
            diagnostics.error(Report::new(rule, Location::node(item, node), message));
        }
    }
}

/// What a declaration asks for that no rule allows: deriving a trait that cannot be derived
/// (TYP-24), or type parameters of a name for several effects (EFF-37).
fn not_allowed(item: ItemId, signature: &Signature, context: &Context<'_>) -> Option<Report> {
    if let SignatureKind::Type(definition, derived) = &signature.kind {
        let mut problems = derived.iter().filter_map(|derived| {
            let (message, note) = problem_of_derived(derived, definition, context)?;
            let place = Location::node(item, derived.node);
            Some(Report::new(SpecRule::TYP_24, place, message).note(note))
        });
        return problems.next();
    }
    match context.program().item(item)?.kind {
        ItemKind::EffectAlias => {
            let has_parameters = !signature.generics.is_empty();
            let message = written::EFFECT_NAMES.to_owned();
            let place = context.name_of(item);
            has_parameters.then(|| Report::new(SpecRule::EFF_37, place, message))
        }
        ItemKind::Function
        | ItemKind::ExternFunction(_)
        | ItemKind::TraitFunction
        | ItemKind::ImplFunction
        | ItemKind::Trait
        | ItemKind::Impl
        | ItemKind::Effect(_)
        | ItemKind::Const
        | ItemKind::Type(..)
        | ItemKind::Test => None,
    }
}

/// Why a trait after `deriving` cannot be derived (TYP-24). The resolver writes the
/// implementations that it can, and an `opaque` type around another passes on all others
/// (MOD-17).
fn problem_of_derived(
    derived: &Derived,
    definition: &TypeDefinition,
    context: &Context<'_>,
) -> Option<(String, &'static str)> {
    let Ok(of) = derived.of else { return None };
    let name = context.text(of.name);
    // Only these have a function in parentheses (MOD-21).
    let is_checked = ["Decode", "FromAttribute", "FromColumn"].contains(&name.as_str());
    let (message, note) = if derived.function.is_some() && !is_checked {
        let message = format!("`{name}` cannot have a function in parentheses");
        (
            message,
            "only `Decode`, `FromAttribute`, and `FromColumn` have one, as in `Decode(parse)`",
        )
    } else {
        let is_written = [
            "Eq",
            "Ord",
            "Debug",
            "Display",
            "Encode",
            "Decode",
            "FromRow",
            "FromColumn",
            "Arguments",
            "FromCsv",
            "ToAttribute",
            "FromAttribute",
            "Arbitrary",
        ]
        .contains(&name.as_str());
        if is_written || matches!(definition, TypeDefinition::Wrapper(_)) {
            return None;
        }
        let note = "`deriving` writes only `Eq`, `Ord`, `Debug`, `Encode`, `Decode`, `FromRow`, \
                    `FromCsv`, `Arguments`, `ToAttribute`, `FromAttribute`, and `Arbitrary`, and an \
                    `opaque` type around another type passes on the other traits of that type";
        (format!("`{name}` cannot be derived"), note)
    };
    Some((message, note))
}

/// A parameter of an effect that stands for effects. No rule allows one: only types have such
/// parameters (EFF-02, EFF-38).
fn effect_with_row(item: ItemId, signature: &Signature, context: &Context<'_>) -> Option<Report> {
    let SignatureKind::Effect(_) = &signature.kind else {
        return None;
    };
    let mut generics = signature.generics.iter().enumerate();
    let (_, generic) = generics
        .find(|(position, _)| parameters::is_row_in(signature, ParamId::new(*position), context))?;
    let name = context.text(generic.name);
    let message = format!("`{name}` stands for effects, but the parameters of an effect are types");
    let report = Report::new(
        SpecRule::EFF_38,
        Location::node(item, generic.node),
        message,
    );
    Some(report.note("only a type can have a parameter that stands for effects"))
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

/// Checks the effects and the type parameters of operations (EFF-02, EFF-44). The bounds of type
/// parameters are those of functions.
fn check_operations(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    if let SignatureKind::Effect(operations) = &signature.kind {
        for operation in operations {
            check_operation(item, operation, context, diagnostics);
        }
        remote::check(item, signature, *context, diagnostics);
    }
    let all = generics::all_generics(signature);
    for (position, generic) in all.iter().enumerate().skip(signature.generics.len()) {
        let parameter = ParamId::new(position);
        let mut problem = bounds::problem_of_generic(generic, context);
        if problem.is_none() && generic.is_once {
            let message = written::not_supported("`once` is");
            problem = Some((generic.node, SpecRule::MODE_01, message));
        }
        if problem.is_none() && parameters::is_row_in(signature, parameter, context) {
            let what = "type parameters of operations that stand for effects are";
            let message = written::not_supported(what);
            problem = Some((generic.node, SpecRule::EFF_02, message));
        }
        problem = problem.or_else(|| bound_of_type(generic, context));
        if let Some((node, rule, message)) = problem {
            diagnostics.error(Report::new(rule, Location::node(item, node), message));
        }
    }
}

/// What is not supported yet about a type parameter, or wrong with the types that its bounds fix.
fn problem_of_generic(
    generic: &Generic,
    context: &Context<'_>,
) -> Option<(NodeId, SpecRule, String)> {
    if generic.is_once {
        let message = written::not_supported("`once` is");
        return Some((generic.node, SpecRule::MODE_01, message));
    }
    bounds::problem_of_generic(generic, context)
}

/// `NoFail` after a type parameter that does not stand for effects (EFF-45).
fn bound_of_type(generic: &Generic, context: &Context<'_>) -> Option<(NodeId, SpecRule, String)> {
    let mut bounds = generic.bounds.iter();
    let bound = bounds.find(|bound| bound.of.is_ok_and(|of| context.is_no_fail(of)))?;
    let name = context.text(generic.name);
    let message = format!("`NoFail` is only for effects, but `{name}` stands for a type");
    Some((bound.node, SpecRule::EFF_45, message))
}

/// A trait other than `NoFail` after a type parameter that stands for effects.
fn bound_of_effects(
    generic: &Generic,
    context: &Context<'_>,
) -> Option<(NodeId, SpecRule, String)> {
    for bound in &generic.bounds {
        if let Ok(of) = bound.of
            && !context.is_no_fail(of)
        {
            let (of, name) = (context.text(of.name), context.text(generic.name));
            let message = format!("`{of}` is only for types, but `{name}` stands for effects");
            return Some((bound.node, SpecRule::TYP_20, message));
        }
    }
    None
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
        SignatureKind::Impl(implementation) => {
            let chosen = implementation.types.iter();
            chosen.map(|chosen| chosen.ty).collect()
        }
        SignatureKind::Trait(_)
        | SignatureKind::Test
        | SignatureKind::EffectName(_)
        | SignatureKind::Unsupported => Vec::new(),
    }
}

/// Reports the problems of the types that a declaration mentions directly.
fn check_types(written: &mut Written<'_, '_>, kind: &SignatureKind, source: Source<'_>) {
    let parameters = parameters_in(kind);
    for ty in types_in(kind) {
        if parameters.contains(&ty) {
            written.parameter(ty, source);
        } else {
            written.ty(ty, source);
        }
    }
}

/// The types of the parameters of a function, or of the operations of an effect.
fn parameters_in(kind: &SignatureKind) -> Vec<TypeId> {
    let functions: Vec<&FunctionSignature> = match kind {
        SignatureKind::Function(function) => vec![function],
        SignatureKind::Effect(operations) => operations
            .iter()
            .map(|operation| &operation.function)
            .collect(),
        SignatureKind::Type(..)
        | SignatureKind::Const(_)
        | SignatureKind::Impl(_)
        | SignatureKind::Trait(_)
        | SignatureKind::Test
        | SignatureKind::EffectName(_)
        | SignatureKind::Unsupported => Vec::new(),
    };
    let parameters = functions.iter().flat_map(|function| &function.parameters);
    parameters.map(|parameter| parameter.ty).collect()
}

fn types_of(function: &FunctionSignature) -> impl Iterator<Item = TypeId> {
    let parameters = function.parameters.iter().map(|parameter| parameter.ty);
    parameters.chain([function.result])
}

/// The effects of a function, as seen from its own code.
#[derive(Debug)]
pub struct Effects {
    /// All types in them.
    pub types: Types,
    /// The effects.
    pub row: TyId,
}

/// The effects that a function declares. Returns `None` for other declarations.
#[must_use]
pub fn effects(item: ItemId, signature: &Signature, context: &Context<'_>) -> Option<Effects> {
    let SignatureKind::Function(function) = &signature.kind else {
        return None;
    };
    let mut types = Types::default();
    let arguments = checker::own_parameters(item, signature, context, &mut types);
    let source = Source::new(signature, &arguments);
    let row = Written::silent(*context, item, &mut types, |written| {
        written.row(&function.effects, source, NodeId::ROOT)
    });
    Some(Effects { types, row })
}
