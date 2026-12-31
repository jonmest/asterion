//! What the check of MIR knows of handlers: the effects that locals have handlers of, and which handlers the
//! functions of a trait get (ARC-19, decision 0117).

use asterion_core::Ty;
use asterion_mir::{Effect, EffectId, Member, MemberId};
use asterion_span::{ItemId, UnorderedMap};

use crate::context::{self, Context};
use crate::problem::{Lowered, Problem};
use crate::statics;

/// The effects that locals have handlers of. Each is there once.
#[derive(Default)]
pub(crate) struct Handled {
    pub(crate) all: Vec<Effect>,
    known: UnorderedMap<Ty, EffectId>,
    /// The functions of traits whose implementations get some of these handlers.
    pub(crate) of_traits: Vec<Member>,
    members: UnorderedMap<ItemId, MemberId>,
}

impl Context<'_> {
    /// The effect whose handler a local has.
    pub(crate) fn handled(&mut self, effect: &Ty) -> Lowered<EffectId> {
        let Ty::Effect { id, .. } = effect else {
            return Err(Problem::Broken(
                "a handler of something that is not an effect",
            ));
        };
        if let Some(found) = self.handled.known.get(effect) {
            return Ok(*found);
        }
        let declared = self.core.declared.effects.iter();
        let position = declared.clone().position(|other| other.id == *id);
        let operations = self.effect(*id)?.operations.len();
        let known =
            EffectId(u32::try_from(self.handled.all.len()).map_err(|_| context::too_large())?);
        self.handled.all.push(Effect {
            key: self.key_names.text(effect),
            declaration: position
                .and_then(|at| u32::try_from(at).ok())
                .ok_or_else(context::too_large)?,
            operations: u32::try_from(operations).map_err(|_| context::too_large())?,
            is_open: statics::has_parameter(effect),
        });
        self.handled.known.insert(effect.clone(), known);
        Ok(known)
    }

    /// A function of a trait for which implementations get handlers as arguments, for the check of MIR.
    pub(crate) fn handled_member(&mut self, wanted: ItemId) -> Lowered<Option<MemberId>> {
        let direct = self.direct.of(wanted).to_vec();
        if direct.is_empty() {
            return Ok(None);
        }
        if let Some(found) = self.handled.members.get(&wanted) {
            return Ok(Some(*found));
        }
        let mut handlers = Vec::new();
        for effect in &direct {
            handlers.push(self.handled(effect)?);
        }
        let (declared, _) = self.member(wanted)?;
        let mut members = self
            .core
            .implementations
            .iter()
            .flat_map(|of| &of.functions);
        let name = members.find(|member| member.wanted == wanted);
        let name = name.map_or("", |member| member.name.as_str());
        let known = MemberId(
            u32::try_from(self.handled.of_traits.len()).map_err(|_| context::too_large())?,
        );
        self.handled.of_traits.push(Member {
            name: format!("{}.{name}", declared.name),
            handlers,
        });
        self.handled.members.insert(wanted, known);
        Ok(Some(known))
    }
}
