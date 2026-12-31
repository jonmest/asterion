//! Reports the traits that the types of an effect with `deriving (Remote)` need, once for each
//! type (PRG-20).
//!
//! The code that `deriving (Remote)` writes is checked like any other code, but its errors point at
//! the parts of the effect that the code copied. Checking the types of the operations here gives
//! one message for all the traits of one type, at the type in the operation, and points at the
//! declaration of the type that needs to change.

use asterion_diag::Diagnostics;
use asterion_resolve::{
    ItemKind, Operation, Payload, Sent, Signature, SignatureKind, TypeDefinition, TypeId,
};
use asterion_span::{ItemId, NodeId};
use asterion_spec::library::paths;

use crate::context::Context;
use crate::traits::search::{Missing, Search};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Unifier;
use crate::types::written::{Source, Written};

/// What a type of a parameter needs to be compared and sent.
const CALL_TRAITS: [&str; 4] = ["Eq", "Debug", "Encode", "Decode"];
/// What a type of a result or a failure needs to be sent.
const ANSWER_TRAITS: [&str; 2] = ["Encode", "Decode"];

/// Checks the types of the operations that `deriving (Remote)` sends.
pub(crate) fn check(
    item: ItemId,
    signature: &Signature,
    context: Context<'_>,
    diagnostics: &mut Diagnostics,
) {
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

    fn traits(self) -> &'static [&'static str] {
        match self {
            Self::Call => &CALL_TRAITS,
            Self::Answer => &ANSWER_TRAITS,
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

    /// The `T` of a result `Feed[T]`, which is what the answer carries (PRG-24).
    fn value_of_stream(&self, stream: TypeId) -> TypeId {
        if let asterion_resolve::TypeRef::Named(_, arguments) =
            &self.signature.types[stream].content
        {
            return arguments.first().copied().unwrap_or(stream);
        }
        stream
    }

    fn uses(&mut self) -> Vec<UseSite> {
        let signature = self.signature;
        let SignatureKind::Effect(operations) = &signature.kind else {
            return Vec::new();
        };
        let mut uses = Vec::new();
        let remote = operations
            .iter()
            .filter(|operation| operation.sent != Sent::Nothing);
        for operation in remote {
            for parameter in &operation.function.parameters {
                self.add(&mut uses, parameter.ty, Role::Call);
            }
            let result = operation.function.result;
            let sent = if operation.sent == Sent::Values {
                self.value_of_stream(result)
            } else {
                result
            };
            self.add(&mut uses, sent, Role::Answer);
            if let Some(failure) = failure(self.context, operation) {
                self.add(&mut uses, failure, Role::Answer);
            }
        }
        uses
    }

    fn groups(&mut self, uses: &[UseSite]) -> Vec<Group> {
        let context = self.context;
        let mut groups = Vec::new();
        for site in uses {
            for name in site.role.traits().iter().copied() {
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

fn failure(context: Context<'_>, operation: &Operation) -> Option<TypeId> {
    let fail = context.fail()?;
    let mut effects = operation.function.effects.effects.iter();
    let effect = effects.find(|effect| effect.effect == fail)?;
    effect.arguments.first().copied()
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
