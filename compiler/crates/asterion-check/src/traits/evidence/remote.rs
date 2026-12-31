//! Reports the types of an effect with an `api` that cannot be sent to another program, once for each
//! type (PRG-20).
//!
//! The file that `asterion api write` makes would have errors about them too, but nobody wrote that. Here
//! the message is at the type in the operation, and points at the declaration that needs to change.

use asterion_diag::Diagnostics;
use asterion_resolve::{
    ItemKind, Payload, Signature, SignatureKind, TypeDefinition, TypeId, TypeRef,
};
use asterion_span::{ItemId, NodeId};
use asterion_spec::library::{names, paths};

use crate::context::Context;
use crate::traits::search::{Missing, Search};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Unifier;
use crate::types::written::{Source, Written};

/// What a type needs to be sent.
const TRAITS: [&str; 2] = ["Encode", "Decode"];

/// Checks the types of the operations of an effect that another program answers.
pub(crate) fn check(
    item: ItemId,
    signature: &Signature,
    context: Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    if !has_api(item, context) {
        return;
    }
    let mut scan = Scan::new(item, signature, context);
    let uses = scan.uses();
    let groups = scan.groups(&uses);
    let reports = scan.reports(&groups);
    for report in reports {
        diagnostics.error(report);
    }
}

/// A type that a call or an answer sends, and where it is written.
struct UseSite {
    ty: TyId,
    node: NodeId,
    role: Role,
}

/// The signature and type arguments of a type, for reading its fields.
#[derive(Clone, Copy)]
struct Fields<'signature, 'arguments> {
    signature: &'signature Signature,
    arguments: &'arguments [TyId],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Call,
    Answer,
}

impl Role {
    pub(super) fn phrase(self) -> &'static str {
        match self {
            Self::Call => "a call",
            Self::Answer => "an answer",
        }
    }
}

/// The traits missing from one type, with the first place that sends it.
pub(super) struct Group {
    pub(super) ty: TyId,
    pub(super) written: TyId,
    pub(super) node: NodeId,
    pub(super) role: Role,
    pub(super) traits: Vec<ItemId>,
}

/// The types of an effect and what the checker found out about them.
pub(super) struct Scan<'program, 'state> {
    pub(super) item: ItemId,
    pub(super) signature: &'state Signature,
    pub(super) context: Context<'program>,
    pub(super) unifier: Unifier,
}

impl<'program, 'state> Scan<'program, 'state> {
    fn new(item: ItemId, signature: &'state Signature, context: Context<'program>) -> Self {
        Self {
            item,
            signature,
            context,
            unifier: Unifier::default(),
        }
    }

    fn convert(&mut self, ty: TypeId) -> TyId {
        let arguments = [];
        let fields = Fields {
            signature: self.signature,
            arguments: &arguments,
        };
        self.convert_in(fields, ty)
    }

    fn convert_in(&mut self, fields: Fields<'_, '_>, ty: TypeId) -> TyId {
        let source = Source::new(fields.signature, fields.arguments);
        let types = &mut self.unifier.types;
        Written::silent(self.context, self.item, types, |written| {
            written.ty(ty, source)
        })
    }

    fn add(&mut self, uses: &mut Vec<UseSite>, ty: TypeId, role: Role) {
        let node = self.signature.types[ty].node;
        let ty = self.convert(ty);
        uses.push(UseSite { ty, node, role });
    }

    /// What the answer of an operation carries: the `T` of `Feed[T]`, both types of `Result[T, X]`, or the
    /// whole result (PRG-20, PRG-24).
    fn answered(&self, result: TypeId) -> Vec<TypeId> {
        let context = self.context;
        if let TypeRef::Named(item, arguments) = &self.signature.types[result].content {
            let is_result = context.prelude_type("Result") == Some(*item);
            if is_result || context.is(*item, names::FEED) {
                return arguments.to_vec();
            }
        }
        vec![result]
    }

    fn uses(&mut self) -> Vec<UseSite> {
        let signature = self.signature;
        let SignatureKind::Effect(operations) = &signature.kind else {
            return Vec::new();
        };
        let mut uses = Vec::new();
        for operation in operations {
            for parameter in &operation.function.parameters {
                self.add(&mut uses, parameter.ty, Role::Call);
            }
            for sent in self.answered(operation.function.result) {
                self.add(&mut uses, sent, Role::Answer);
            }
        }
        uses
    }

    fn groups(&mut self, uses: &[UseSite]) -> Vec<Group> {
        let context = self.context;
        let mut groups = Vec::new();
        for site in uses {
            for name in TRAITS {
                let Some(of) = trait_named(context, name) else {
                    continue;
                };
                let mut seen = Vec::new();
                if let Some((ty, of)) = self.missing_in(site.ty, of, &mut seen) {
                    record(&mut groups, ty, of, site);
                }
            }
        }
        groups
    }

    /// The innermost type inside `ty` that does not implement `of`, if `ty` does not implement it.
    /// What a type with an implementation has inside does not matter, as for a `Map`.
    fn missing_in(
        &mut self,
        ty: TyId,
        of: ItemId,
        seen: &mut Vec<(TyId, ItemId)>,
    ) -> Option<(TyId, ItemId)> {
        let key = (ty, of);
        if seen.contains(&key) {
            return None;
        }
        seen.push(key);
        let here = self.missing_here(ty, of);
        let found = here.and_then(|here| self.missing_nested(ty, of, seen).or(Some(here)));
        seen.pop();
        found
    }

    fn missing_here(&mut self, ty: TyId, of: ItemId) -> Option<(TyId, ItemId)> {
        let context = self.context;
        let signature = self.signature;
        let found = Search::new(context, signature, &mut self.unifier).find(ty, of);
        match found {
            Err(Missing::Implementation { ty, of }) => Some((ty, of)),
            Ok(_) | Err(Missing::TooLarge | Missing::Unclear { .. }) => None,
        }
    }

    fn missing_nested(
        &mut self,
        ty: TyId,
        of: ItemId,
        seen: &mut Vec<(TyId, ItemId)>,
    ) -> Option<(TyId, ItemId)> {
        let value = self.unifier.get(ty).clone();
        match value {
            Ty::Array(element) => self.missing_in(element, of, seen),
            Ty::Tuple(parts) => {
                for part in &parts {
                    if let Some(found) = self.missing_in(*part, of, seen) {
                        return Some(found);
                    }
                }
                None
            }
            // What is inside of a stream is nothing to change.
            Ty::Named(item, _) if self.context.is_stream(item) => None,
            Ty::Named(item, arguments) => self.missing_named(item, &arguments, of, seen),
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => None,
        }
    }

    fn missing_named(
        &mut self,
        item: ItemId,
        arguments: &[TyId],
        of: ItemId,
        seen: &mut Vec<(TyId, ItemId)>,
    ) -> Option<(TyId, ItemId)> {
        let declared = self.context.declared(item)?;
        let (signature, definition) = (declared.signature, declared.definition);
        let fields = Fields {
            signature,
            arguments,
        };
        match definition {
            TypeDefinition::Record(all) => {
                for field in all {
                    let ty = self.convert_in(fields, field.ty);
                    if let Some(found) = self.missing_in(ty, of, seen) {
                        return Some(found);
                    }
                }
            }
            TypeDefinition::Sum(variants) => {
                for variant in variants {
                    let found = self.missing_payload(fields, &variant.payload, of, seen);
                    if found.is_some() {
                        return found;
                    }
                }
            }
            TypeDefinition::Alias(target) | TypeDefinition::Wrapper(target) => {
                let ty = self.convert_in(fields, *target);
                if let Some(found) = self.missing_in(ty, of, seen) {
                    return Some(found);
                }
            }
        }
        None
    }

    fn missing_payload(
        &mut self,
        fields: Fields<'_, '_>,
        payload: &Payload,
        of: ItemId,
        seen: &mut Vec<(TyId, ItemId)>,
    ) -> Option<(TyId, ItemId)> {
        match payload {
            Payload::Nothing => None,
            Payload::Positional(parts) => {
                for part in parts {
                    let ty = self.convert_in(fields, *part);
                    if let Some(found) = self.missing_in(ty, of, seen) {
                        return Some(found);
                    }
                }
                None
            }
            Payload::Labeled(all) => {
                for field in all {
                    let ty = self.convert_in(fields, field.ty);
                    if let Some(found) = self.missing_in(ty, of, seen) {
                        return Some(found);
                    }
                }
                None
            }
        }
    }
}

/// Whether `let api: Api` stands beside the effect.
fn has_api(effect: ItemId, context: Context<'_>) -> bool {
    let program = context.program();
    let api = program.symbols.find("api");
    let api = api.and_then(|name| (program.trees)(effect.file).named(name));
    let signature = api.and_then(|api| (context.signatures)(api.id));
    let Some(signature) = signature else {
        return false;
    };
    let SignatureKind::Const(ty) = signature.kind else {
        return false;
    };
    let TypeRef::Named(item, _) = signature.types[ty].content else {
        return false;
    };
    context.is(item, names::REMOTE_API)
}

fn trait_named(context: Context<'_>, name: &str) -> Option<ItemId> {
    if let Some(of) = context.prelude_trait(name) {
        return Some(of);
    }
    let program = context.program();
    let file = program.modules.find(paths::ENCODING)?;
    let symbol = program.symbols.intern(name);
    let found = program.given(file, symbol)?.item;
    matches!(found.kind, ItemKind::Trait).then_some(found.id)
}

fn record(groups: &mut Vec<Group>, ty: TyId, of: ItemId, site: &UseSite) {
    if let Some(group) = groups.iter_mut().find(|group| group.ty == ty) {
        if !group.traits.contains(&of) {
            group.traits.push(of);
        }
        if site.role == Role::Call {
            group.role = Role::Call;
        }
        return;
    }
    groups.push(Group {
        ty,
        written: site.ty,
        node: site.node,
        role: site.role,
        traits: vec![of],
    });
}
