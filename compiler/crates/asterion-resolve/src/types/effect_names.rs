//! Names for several effects: `effect App = Db, Clock, Log` (EFF-37). After the names of a
//! program are resolved, each such name in a row is replaced by the effects that it stands for,
//! so that every later step sees only effects.

use asterion_diag::ErrorReported;
use asterion_span::{Arena, ItemId};

use super::copy::{Target, copy_effect};
use super::written::{EffectRef, Row, TypeId, TypeRef};
use crate::code::tree::{Body, Expr, Located};
use crate::signature::{Signature, SignatureKind};

type Types = Arena<Located<TypeRef>>;

/// What one name stands for.
struct Named {
    /// The declaration of the name.
    item: ItemId,
    /// The types of its declaration.
    types: Types,
    row: Row,
}

/// All names with what they stand for, in the order of the declarations. There are few.
type AllNamed = Vec<Named>;

fn find(named: &AllNamed, item: ItemId) -> Option<&Named> {
    let mut all = named.iter();
    all.find(|named| named.item == item)
}

/// The names for several effects of a program.
#[derive(Default)]
pub struct EffectNames {
    named: AllNamed,
}

impl EffectNames {
    /// Finds the names among the declarations of a program. A name that stands for itself, also
    /// through other names, is left out: it stays in the rows, and is reported where it is
    /// declared.
    pub fn new<'program>(signatures: impl Iterator<Item = (ItemId, &'program Signature)>) -> Self {
        let mut named = AllNamed::new();
        for (item, signature) in signatures {
            let SignatureKind::EffectName(row) = &signature.kind else {
                continue;
            };
            // A name has no type parameters (EFF-37). One with them is reported by the checker.
            if signature.generics.is_empty() {
                let (types, row) = (signature.types.clone(), row.clone());
                named.push(Named { item, types, row });
            }
        }
        let items = named.iter().map(|named| named.item);
        let circular: Vec<ItemId> = items
            .filter(|item| reaches(&named, *item, *item, &mut Vec::new()))
            .collect();
        named.retain(|named| !circular.contains(&named.item));
        Self { named }
    }

    /// Replaces the names in all rows of a signature.
    pub fn expand(&self, signature: &mut Signature) {
        if self.named.is_empty() {
            return;
        }
        let types = &mut signature.types;
        match &mut signature.kind {
            SignatureKind::Function(function) => {
                function.effects = self.row(&function.effects, types);
            }
            SignatureKind::Effect(operations) => {
                for operation in operations {
                    operation.function.effects = self.row(&operation.function.effects, types);
                }
            }
            SignatureKind::EffectName(row) => *row = self.row(row, types),
            SignatureKind::Type(..)
            | SignatureKind::Const(_)
            | SignatureKind::Test
            | SignatureKind::Trait(_)
            | SignatureKind::TraitName(_)
            | SignatureKind::Impl(_)
            | SignatureKind::Unsupported => {}
        }
        self.inside_types(types);
    }

    /// Replaces the names in all rows that are written in code.
    pub fn expand_body(&self, body: &mut Body) {
        if self.named.is_empty() {
            return;
        }
        let closures: Vec<_> = body.expressions.iter().map(|(id, _)| id).collect();
        for id in closures {
            let Expr::Closure(closure) = &mut body.expressions[id].content else {
                continue;
            };
            if let Some(row) = &closure.effects {
                closure.effects = Some(self.row(row, &mut body.types));
            }
        }
        self.inside_types(&mut body.types);
    }

    /// Replaces the names in the rows of function types and of type arguments.
    fn inside_types(&self, types: &mut Types) {
        let mut done = 0;
        // A replaced name can add types, which can have rows of their own.
        while done < types.len() {
            let all: Vec<TypeId> = types.iter().map(|(id, _)| id).skip(done).collect();
            done = types.len();
            for id in all {
                let Some(row) = row_of(&mut types[id].content).map(|row| row.clone()) else {
                    continue;
                };
                let row = self.row(&row, types);
                if let Some(old) = row_of(&mut types[id].content) {
                    *old = row;
                }
            }
        }
    }

    /// The row with the effects of each name in place of the name.
    fn row(&self, row: &Row, types: &mut Types) -> Row {
        let mut effects = Vec::new();
        let mut error = row.error;
        for effect in &row.effects {
            // Type arguments after a name are reported by the checker.
            let named = find(&self.named, effect.effect);
            match named.filter(|_| effect.arguments.is_empty()) {
                Some(named) => {
                    let mut target = Target {
                        types,
                        arguments: &[],
                        node: effect.node,
                    };
                    let problem = self.add(named, &mut target, &mut effects);
                    error = error.or(problem);
                }
                None => effects.push(effect.clone()),
            }
        }
        Row {
            effects: effects.into(),
            variable: row.variable,
            error,
        }
    }

    /// Adds the effects that a name stands for. Returns the error in its row, if it has one.
    fn add(
        &self,
        named: &Named,
        to: &mut Target<'_>,
        effects: &mut Vec<EffectRef>,
    ) -> Option<ErrorReported> {
        let mut error = named.row.error;
        for member in &named.row.effects {
            if let Some(inner) = find(&self.named, member.effect) {
                error = error.or(self.add(inner, to, effects));
                continue;
            }
            let Some(member) = copy_effect(to, &named.types, member) else {
                continue;
            };
            // A name can stand for an effect that the row has already.
            let is_there = |other: &EffectRef| same_effect(other, &member);
            if !effects.iter().any(is_there) {
                effects.push(member);
            }
        }
        error
    }
}

/// Whether two effects without type arguments are the same one.
fn same_effect(one: &EffectRef, other: &EffectRef) -> bool {
    one.effect == other.effect && one.arguments.is_empty() && other.arguments.is_empty()
}

/// The row that is written in a type, if it has one.
fn row_of(content: &mut TypeRef) -> Option<&mut Row> {
    match content {
        TypeRef::Function(function) => Some(&mut function.effects),
        TypeRef::Row(row) => Some(row),
        TypeRef::Error(_)
        | TypeRef::Primitive(_)
        | TypeRef::Array(_)
        | TypeRef::Named(..)
        | TypeRef::Param(_)
        | TypeRef::Associated(..)
        | TypeRef::Own(_)
        | TypeRef::Chosen(..)
        | TypeRef::Tuple(_)
        | TypeRef::WithModes(..) => None,
    }
}

/// Whether the name `from` stands for `goal`, directly or through other names, also inside of
/// the types of its declaration.
fn reaches(named: &AllNamed, from: ItemId, goal: ItemId, seen: &mut Vec<ItemId>) -> bool {
    let Some(name) = find(named, from) else {
        return false;
    };
    if seen.contains(&from) {
        return false;
    }
    seen.push(from);
    let in_types = name.types.iter().filter_map(|(_, ty)| match &ty.content {
        TypeRef::Function(function) => Some(&function.effects),
        TypeRef::Row(row) => Some(row),
        TypeRef::Error(_)
        | TypeRef::Primitive(_)
        | TypeRef::Array(_)
        | TypeRef::Named(..)
        | TypeRef::Param(_)
        | TypeRef::Associated(..)
        | TypeRef::Own(_)
        | TypeRef::Chosen(..)
        | TypeRef::Tuple(_)
        | TypeRef::WithModes(..) => None,
    });
    let rows = in_types.chain([&name.row]);
    let mut members = rows.flat_map(|row| row.effects.iter().map(|effect| effect.effect));
    members.any(|member| member == goal || reaches(named, member, goal, seen))
}

/// Whether a name for several effects still names such a name. After the names are replaced,
/// that is only so for a name that stands for itself.
#[must_use]
pub fn stands_for_itself<'program>(
    signature: &Signature,
    signatures: &dyn Fn(ItemId) -> Option<&'program Signature>,
) -> bool {
    let SignatureKind::EffectName(row) = &signature.kind else {
        return false;
    };
    let is_name = |effect: &EffectRef| {
        let signature = signatures(effect.effect);
        signature.is_some_and(|signature| matches!(signature.kind, SignatureKind::EffectName(_)))
    };
    row.effects.iter().any(is_name)
}
