//! Operations with type parameters of their own, such as `fn pick[T](items: Array[T]) ->
//! Option[T]` (EFF-02).
//!
//! A clause for such an operation works for every type. There, each type parameter is one that the
//! declaration around the `handle` gets in addition to its own, so that it can be compared only with
//! itself, and its bounds say what it implements.

use std::borrow::Cow;

use asterion_diag::Report;
use asterion_resolve::{
    Body, Expr, Generic, Operation, ParamId, Primitive, Signature, SignatureKind,
};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::ClauseTypes;
use crate::checker::Checker;
use crate::context::Context;
use crate::traits::bounds;
use crate::traits::search::Need;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, VariableKind};
use crate::types::written::{Source, Written};

/// A type that a bound of a type parameter of an operation fixes, in a clause for it. The bound is
/// written in the effect, where the type parameters of the effect stand for its type arguments in
/// the clause, so it is kept as a complete type.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FixedInClause {
    pub(crate) parameter: ParamId,
    /// The trait that declares the type.
    pub(crate) by: ItemId,
    pub(crate) name: Symbol,
    pub(crate) ty: TyId,
}

/// The type parameters of an effect and of all of its operations, in the order of their positions.
pub(crate) fn all_generics(signature: &Signature) -> Cow<'_, [Generic]> {
    let SignatureKind::Effect(operations) = &signature.kind else {
        return Cow::Borrowed(&signature.generics);
    };
    if operations
        .iter()
        .all(|operation| operation.generics.is_empty())
    {
        return Cow::Borrowed(&signature.generics);
    }
    let own = operations.iter().flat_map(|operation| &operation.generics);
    Cow::Owned(signature.generics.iter().chain(own).cloned().collect())
}

/// The signature of a declaration with the type parameters in `all`, which are those of
/// [`all_generics`].
pub(crate) fn with_all_generics<'signature>(
    signature: &'signature Signature,
    all: &[Generic],
) -> Cow<'signature, Signature> {
    if all.len() == signature.generics.len() {
        return Cow::Borrowed(signature);
    }
    Cow::Owned(Signature {
        generics: all.to_vec(),
        ..signature.clone()
    })
}

/// The signature of an effect with the type parameters of all of its operations, where only those
/// of `operation` have bounds. Those of the effect are checked where it is named (TYP-20).
pub(crate) fn only_bounds_of(signature: &Signature, operation: &Operation) -> Signature {
    let first = first_of(signature, operation.name);
    let own = first..first + operation.generics.len();
    let mut generics = all_generics(signature).into_owned();
    for (position, generic) in generics.iter_mut().enumerate() {
        if !own.contains(&position) {
            generic.bounds.clear();
        }
    }
    Signature {
        generics,
        ..signature.clone()
    }
}

/// The types in the signature of an effect, whose type parameters are `generics`: those of the
/// effect, and then those of its operations.
pub(crate) fn source<'source>(
    signature: &'source Signature,
    generics: &'source [Generic],
    arguments: &'source [TyId],
) -> Source<'source> {
    Source {
        generics,
        ..Source::new(signature, arguments)
    }
}

/// The position of the first type parameter of an operation of an effect.
pub(crate) fn first_of(signature: &Signature, name: Symbol) -> usize {
    let SignatureKind::Effect(operations) = &signature.kind else {
        return signature.generics.len();
    };
    let before = operations
        .iter()
        .take_while(|operation| operation.name != name);
    let before = before.map(|operation| operation.generics.len());
    signature.generics.len() + before.sum::<usize>()
}

/// What the type parameters in `generics` have to implement. The first one has the position
/// `first`.
pub(crate) fn needs_of(generics: &[Generic], first: usize, context: &Context<'_>) -> Vec<Need> {
    let mut needs = Vec::new();
    for (position, generic) in generics.iter().enumerate() {
        let traits = generic.bounds.iter().filter_map(|bound| bound.of.ok());
        let traits = traits.filter(|of| !context.is_no_fail(*of));
        for of in traits {
            let need = Need {
                parameter: first + position,
                of,
            };
            // `T: Show + Show` asks for the same twice.
            if !needs.contains(&need) {
                needs.push(need);
            }
        }
    }
    needs
}

/// What the type parameters of the clauses in some code have to implement, in their order.
#[must_use]
pub fn needs_of_clauses(clauses: &[ClauseTypes], context: &Context<'_>) -> Vec<Need> {
    let needs = clauses
        .iter()
        .map(|clause| needs_of(&clause.generics, clause.first, context));
    needs.flatten().collect()
}

/// The type parameters of the operations of the clauses in some code, after those of the
/// declaration.
pub(crate) fn clause_types(
    signature: &Signature,
    body: &Body,
    context: &Context<'_>,
) -> Vec<ClauseTypes> {
    let mut found = Vec::new();
    let mut first = signature.generics.len();
    for (_, expr) in body.expressions.iter() {
        let Expr::Handle { clauses, .. } = &expr.content else {
            continue;
        };
        for clause in clauses {
            let Ok(effect) = &clause.effect else { continue };
            let Some(operation) = operation(effect.effect, clause.operation, context) else {
                continue;
            };
            if operation.generics.is_empty() {
                continue;
            }
            // Their types belong to the effect, so `Checker::fix_in_clause` keeps what they fix.
            let mut generics = operation.generics.clone();
            for generic in &mut generics {
                for bound in &mut generic.bounds {
                    bound.bindings.clear();
                }
            }
            found.push(ClauseTypes {
                node: clause.node,
                effect: effect.effect,
                operation: clause.operation,
                first,
                generics,
            });
            first += operation.generics.len();
        }
    }
    found
}

/// The signature of a declaration with the type parameters of the clauses in its code.
pub(crate) fn with_clause_types<'signature>(
    signature: &'signature Signature,
    clauses: &[ClauseTypes],
) -> Cow<'signature, Signature> {
    if clauses.is_empty() {
        return Cow::Borrowed(signature);
    }
    let mut signature = signature.clone();
    let generics = clauses
        .iter()
        .flat_map(|clause| clause.generics.iter().cloned());
    signature.generics.extend(generics);
    Cow::Owned(signature)
}

fn operation<'program>(
    effect: ItemId,
    name: Symbol,
    context: &Context<'program>,
) -> Option<&'program Operation> {
    let declared = context.effect(effect)?;
    declared
        .operations
        .iter()
        .find(|operation| operation.name == name)
}

impl Checker<'_, '_> {
    /// The type arguments of an operation where it is called: those of the effect, and new
    /// variables for its own.
    pub(crate) fn operation_arguments(
        &mut self,
        effect: ItemId,
        operation: &Operation,
        of_effect: &[TyId],
    ) -> Box<[TyId]> {
        let Some(declared) = self.context.effect(effect) else {
            return of_effect.into();
        };
        let mut arguments = self.fill(of_effect, first_of(declared.signature, operation.name));
        for generic in &operation.generics {
            let origin = Origin::Generic {
                name: generic.name,
                of: operation.name,
            };
            let variable = self
                .unifier
                .variable(VariableKind::Any, origin, generic.node);
            arguments.push(variable);
        }
        arguments.into()
    }

    /// The type arguments of an operation in a clause: those of the effect, and the type parameters
    /// of the clause.
    pub(crate) fn clause_arguments(
        &mut self,
        effect: ItemId,
        operation: &Operation,
        of_effect: &[TyId],
        clause: NodeId,
    ) -> Box<[TyId]> {
        let Some(declared) = self.context.effect(effect) else {
            return of_effect.into();
        };
        let mut arguments = self.fill(of_effect, first_of(declared.signature, operation.name));
        let mut own = self.clause_types.iter();
        let Some(first) = own.find(|own| own.node == clause).map(|own| own.first) else {
            return arguments.into();
        };
        let positions = first..first + operation.generics.len();
        let parameters = positions.map(|position| Ty::Param(ParamId::new(position)));
        arguments.extend(parameters.map(|ty| self.unifier.types.add(ty)));
        self.fix_in_clause(declared.signature, operation, &arguments, first);
        arguments.into()
    }

    /// Remembers the types that the bounds of the type parameters of an operation fix, as they are
    /// in a clause whose type arguments are `arguments`. `first` is the position of the first type
    /// parameter of the clause.
    fn fix_in_clause(
        &mut self,
        effect: &Signature,
        operation: &Operation,
        arguments: &[TyId],
        first: usize,
    ) {
        let all = all_generics(effect);
        let source = source(effect, &all, arguments);
        let own = first_of(effect, operation.name);
        for (position, generic) in operation.generics.iter().enumerate() {
            let Some(of) = arguments.get(own + position).copied() else {
                continue;
            };
            for fixed in bounds::fixed(&generic.bounds, &self.context) {
                let types = &mut self.unifier.types;
                let ty = Written::silent(self.context, self.item, types, |written| {
                    written.fixed(fixed, of, source, generic.node)
                });
                self.unifier.fixed.push(FixedInClause {
                    parameter: ParamId::new(first + position),
                    by: fixed.by,
                    name: fixed.name,
                    ty,
                });
            }
        }
    }

    /// The type arguments of the effect, and others for the positions of the type parameters of
    /// other operations, which the types of this one never mention.
    fn fill(&mut self, of_effect: &[TyId], first: usize) -> Vec<TyId> {
        let mut arguments = of_effect.to_vec();
        let unused = self.unifier.types.primitive(Primitive::Never);
        arguments.resize(first.max(of_effect.len()), unused);
        arguments
    }

    /// Reports types that are older than a clause and now contain one of its type parameters
    /// (EFF-02). `before` is the number of variables before the clause.
    pub(crate) fn check_escape(&mut self, clause: NodeId, before: usize) {
        let mut own = self.clause_types.iter();
        let Some(own) = own.find(|own| own.node == clause) else {
            return;
        };
        let (first, count) = (own.first, own.generics.len());
        let older = self.unifier.older_than(before);
        let own = first..first + count;
        let escaped = older.into_iter().find_map(|ty| {
            let found = self.unifier.parameters_in(ty).into_iter();
            found
                .map(ParamId::position)
                .find(|position| own.contains(position))
        });
        let Some(position) = escaped else { return };
        let generic = self.signature.generics.get(position);
        let name = generic.map_or_else(String::new, |generic| self.text(generic.name));
        let message = format!(
            "a value whose type contains `{name}` cannot be used outside of this clause, because \
             `{name}` can be another type in each call of the operation"
        );
        let report = Report::new(SpecRule::EFF_02, self.place(clause), message);
        self.report(report);
    }
}
