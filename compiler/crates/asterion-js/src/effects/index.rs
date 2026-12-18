//! Program-wide waiting-handler index shared by the planner and code generator (EFF-26).

use asterion_core::{Associated, ChosenType, Evidence, Foreign, Implementation, Member, Ty, Used};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::effects::rows::{self, MemberMap, ParamWait, RowWait, SignatureInfo};
use crate::effects::waiting::{CallSite, ClosureKind, ValueWaiting, WaitEnv, Waiting};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Upgrade {
    Keep,
    ToNow,
}

/// Signatures and waiting-handler facts discovered for a program with `std/async`.
#[derive(Debug)]
pub(crate) struct WaitingIndex {
    pub(crate) async_effect: ItemId,
    pub(crate) functions: UnorderedMap<ItemId, SignatureInfo>,
    pub(crate) traits: UnorderedMap<ItemId, SignatureInfo>,
    pub(crate) waiting_handled: UnorderedSet<ItemId>,
    /// The implementations that choose types.
    pub(crate) chosen: UnorderedMap<ItemId, ChosenTypes>,
}

/// The type parameters of an implementation and the types that it chooses (TYP-34).
#[derive(Debug)]
pub(crate) struct ChosenTypes {
    pub(crate) type_parameters: Vec<String>,
    pub(crate) types: Vec<ChosenType>,
}

impl WaitingIndex {
    /// Adds the foreign functions that wait, which are generators as functions with `Async` are
    /// (FFI-12).
    pub(crate) fn with_foreign(mut self, foreign: &[Foreign]) -> Self {
        let row = Ty::Row(Box::new([Ty::Effect {
            id: self.async_effect,
            name: "Async".to_owned(),
            arguments: Box::default(),
        }]));
        let waiting = foreign.iter().filter(|function| function.waits);
        for function in waiting {
            let signature = SignatureInfo::new(&[], &row, &[]);
            self.functions.insert(function.id, signature);
        }
        self
    }

    /// Whether `ty` is the standard `Async` effect.
    pub(crate) fn is_async_effect(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Effect { id, .. } if *id == self.async_effect)
    }

    /// Whether `id` is `Async` or has at least one reachable handler with a waiting clause.
    pub(crate) fn effect_may_wait(&self, id: ItemId) -> bool {
        id == self.async_effect || self.waiting_handled.contains(&id)
    }

    /// The signature summary for `used`, looking up traits for member uses.
    pub(crate) fn signature(&self, used: &Used) -> Option<&SignatureInfo> {
        if used.member.is_some() {
            self.traits.get(&used.function)
        } else {
            self.functions.get(&used.function)
        }
    }

    /// Root environment for compiling or scanning function `id` in `waiting`.
    pub(crate) fn function_env(&self, id: ItemId, waiting: &Waiting) -> WaitEnv {
        let Some(signature) = self.functions.get(&id) else {
            return WaitEnv::default();
        };
        WaitEnv::for_signature(signature, waiting)
    }

    /// Waiting state of a row `ty` when used in a function value (never `RowWait::Now`).
    pub(crate) fn value_row_wait(&self, ty: &Ty, env: &WaitEnv) -> RowWait {
        match ty {
            Ty::Effect { id, .. } if *id == self.async_effect => RowWait::Always,
            Ty::Effect { id, .. } if self.effect_may_wait(*id) => RowWait::Later,
            Ty::Parameter(name) => env.param_wait(name).as_value(),
            Ty::Row(effects) => effects
                .iter()
                .map(|effect| self.value_row_wait(effect, env))
                .max()
                .unwrap_or(RowWait::Never),
            Ty::Effect { .. }
            | Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Named { .. }
            | Ty::Array(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function { .. } => RowWait::Never,
        }
    }

    /// How a closure with `effects` is emitted inside `env`.
    pub(crate) fn closure_kind(&self, effects: &Ty, env: &WaitEnv) -> ClosureKind {
        match self.value_row_wait(effects, env) {
            RowWait::Never => ClosureKind::Plain,
            RowWait::Later | RowWait::Now => ClosureKind::Dual,
            RowWait::Always => ClosureKind::Waiting,
        }
    }

    /// Whether `effect` (or any entry of `effect` if it is a row) can wait right now at `site`.
    pub(crate) fn effect_is_now(&self, effect: &Ty, site: CallSite<'_>) -> bool {
        match effect {
            Ty::Effect { id, .. } if *id == self.async_effect => true,
            Ty::Effect { .. } => {
                let caught = site
                    .effects
                    .handlers
                    .iter()
                    .find(|handler| site.body.variables[**handler].ty == *effect);
                match caught {
                    Some(handler) => site.env.is_handler_waiting(*handler),
                    None => site.env.is_effect_active(effect),
                }
            }
            Ty::Parameter(name) => site.env.param_wait(name).is_now(),
            Ty::Row(effects) => effects.iter().any(|part| self.effect_is_now(part, site)),
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Named { .. }
            | Ty::Array(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function { .. } => false,
        }
    }

    fn call_row_wait(&self, ty: &Ty, site: CallSite<'_>) -> RowWait {
        match ty {
            Ty::Effect { id, .. } if *id == self.async_effect => RowWait::Always,
            Ty::Effect { .. } if self.instantiated_effect_is_now(ty, site) => RowWait::Now,
            Ty::Effect { id, .. } if self.effect_may_wait(*id) => RowWait::Later,
            Ty::Parameter(name) => site.env.param_wait(name),
            Ty::Row(effects) => effects
                .iter()
                .map(|part| self.call_row_wait(part, site))
                .max()
                .unwrap_or(RowWait::Never),
            Ty::Effect { .. }
            | Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Named { .. }
            | Ty::Array(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function { .. } => RowWait::Never,
        }
    }

    fn instantiated_effect_is_now(&self, effect: &Ty, site: CallSite<'_>) -> bool {
        let Ty::Effect { id, .. } = effect else {
            return false;
        };
        if *id == self.async_effect {
            return false;
        }
        let mut matched_exact = false;
        for part in rows::parts(&site.effects.row) {
            if part == effect {
                matched_exact = true;
                if self.effect_is_now(part, site) {
                    return true;
                }
            }
        }
        if matched_exact {
            return false;
        }
        rows::parts(&site.effects.row).iter().any(|part| {
            matches!(part, Ty::Effect { id: other, .. } if other == id)
                && self.effect_is_now(part, site)
        })
    }

    /// Computes the target copy key for a direct or trait call at `site`.
    pub(crate) fn call_waiting(&self, used: &Used, site: CallSite<'_>) -> Waiting {
        let Some(signature) = self.signature(used) else {
            return Waiting::default();
        };
        let mut params = Vec::new();
        for (position, ty) in used.types.iter().enumerate() {
            let raw = if signature.param_in_row(position) {
                self.call_row_wait(ty, site)
            } else {
                self.value_row_wait(ty, site.env)
            };
            let wait = signature.normalize(position, raw);
            if wait != RowWait::Never {
                params.push(ParamWait { position, wait });
            }
        }
        let chosen = |associated: &Associated, position: usize| {
            self.chosen_type(signature, used, associated, position)
        };
        let mut effects = Vec::new();
        for (position, effect) in signature.named_effects.iter().enumerate() {
            let parameters = &signature.type_parameters;
            let instantiated = rows::substitute_with(effect, parameters, &used.types, &chosen);
            if self.instantiated_effect_is_now(&instantiated, site) {
                effects.push(position);
            }
        }
        Waiting { params, effects }
    }

    /// The type that the evidence of `used` chooses for `associated` of its type parameter at
    /// `position`, when an implementation that the call names chooses it itself (TYP-34).
    fn chosen_type(
        &self,
        signature: &SignatureInfo,
        used: &Used,
        associated: &Associated,
        position: usize,
    ) -> Option<Ty> {
        let [of] = associated.path.as_ref() else {
            return None;
        };
        let mut needs = signature.needs.iter();
        let need = needs.position(|need| need.parameter == position && need.of == *of)?;
        let Evidence::Implementation { id, types, .. } = used.evidence.get(need)? else {
            return None;
        };
        let implementation = self.chosen.get(id)?;
        let mut chosen = implementation.types.iter();
        let chosen = chosen.find(|chosen| chosen.name == associated.name)?;
        Some(rows::substitute(
            &chosen.ty,
            &implementation.type_parameters,
            types,
        ))
    }

    /// Computes the copy key (or plain/waiting pair) for an unapplied `Expr::Function`.
    pub(crate) fn value_waiting(&self, used: &Used, env: &WaitEnv) -> ValueWaiting {
        let Some(signature) = self.signature(used) else {
            return ValueWaiting::One(Waiting::default());
        };
        let row = rows::substitute(&signature.effects, &signature.type_parameters, &used.types);
        match self.value_row_wait(&row, env) {
            RowWait::Never => ValueWaiting::One(Waiting {
                params: self.value_params(signature, &used.types, env, Upgrade::Keep),
                effects: Vec::new(),
            }),
            RowWait::Always => ValueWaiting::One(Waiting {
                params: self.value_params(signature, &used.types, env, Upgrade::ToNow),
                effects: self.may_wait_effects(signature),
            }),
            RowWait::Later | RowWait::Now => ValueWaiting::Pair {
                plain: Waiting {
                    params: self.value_params(signature, &used.types, env, Upgrade::Keep),
                    effects: Vec::new(),
                },
                waiting: Waiting {
                    params: self.value_params(signature, &used.types, env, Upgrade::ToNow),
                    effects: self.may_wait_effects(signature),
                },
            },
        }
    }

    fn value_params(
        &self,
        signature: &SignatureInfo,
        types: &[Ty],
        env: &WaitEnv,
        upgrade: Upgrade,
    ) -> Vec<ParamWait> {
        let mut params = Vec::new();
        for (position, ty) in types.iter().enumerate() {
            let mut raw = self.value_row_wait(ty, env);
            if upgrade == Upgrade::ToNow
                && raw == RowWait::Later
                && signature.param_in_row(position)
            {
                raw = RowWait::Now;
            }
            let wait = signature.normalize(position, raw);
            if wait != RowWait::Never {
                params.push(ParamWait { position, wait });
            }
        }
        params
    }

    fn may_wait_effects(&self, signature: &SignatureInfo) -> Vec<usize> {
        let mut effects = Vec::new();
        for (position, effect) in signature.named_effects.iter().enumerate() {
            if let Ty::Effect { id, .. } = effect
                && *id != self.async_effect
                && self.effect_may_wait(*id)
            {
                effects.push(position);
            }
        }
        effects
    }

    /// Translates a trait function copy key into the key of one implementation member's target.
    pub(crate) fn member_waiting(
        &self,
        implementation: &Implementation,
        member: &Member,
        waiting: &Waiting,
    ) -> Waiting {
        let (Some(wanted), Some(target)) = (
            self.traits.get(&member.wanted),
            self.signature(&member.used),
        ) else {
            return Waiting::default();
        };
        let outer = member.used.types.len();
        // The object of the implementation is the same for every row of its type, so a row
        // parameter of the implementation may wait when its closures are called (EFF-38).
        let mut params: Vec<_> = (0..outer)
            .map(|position| ParamWait {
                position,
                wait: target.normalize(position, RowWait::Later),
            })
            .filter(|param| param.wait != RowWait::Never)
            .collect();
        for param in &waiting.params {
            if let Some(inner) = param.position.checked_sub(1) {
                let position = outer + inner;
                let wait = target.normalize(position, param.wait);
                if wait != RowWait::Never {
                    params.push(ParamWait { position, wait });
                }
            }
        }
        let map = MemberMap {
            wanted: &wanted.type_parameters,
            target: &target.type_parameters,
            outer,
            chosen: &implementation.types,
        };
        let effects = self.member_effects(wanted, target, &map, &waiting.effects);
        Waiting { params, effects }
    }

    fn member_effects(
        &self,
        wanted: &SignatureInfo,
        target: &SignatureInfo,
        map: &MemberMap<'_>,
        waiting_effects: &[usize],
    ) -> Vec<usize> {
        let mut effects = Vec::new();
        for position in waiting_effects {
            let Some(trait_effect) = wanted.named_effects.get(*position) else {
                continue;
            };
            let mapped = map.map(trait_effect);
            for (target_position, target_effect) in target.named_effects.iter().enumerate() {
                if !self.is_async_effect(target_effect) && rows::ty_matches(&mapped, target_effect)
                {
                    rows::insert_sorted(&mut effects, target_position);
                }
            }
        }
        effects
    }

    /// Whether this compiled version of a function is a JavaScript generator.
    pub(crate) fn is_generator(&self, id: ItemId, waiting: &Waiting) -> bool {
        self.functions.get(&id).is_some_and(|signature| {
            signature.is_waiting(&waiting.params, &waiting.effects, self.async_effect)
        })
    }

    /// Whether the function or trait member referred to by `used` can be a generator in `waiting`.
    pub(crate) fn may_wait(&self, used: &Used, waiting: &Waiting) -> bool {
        self.signature(used).is_some_and(|signature| {
            signature.is_waiting(&waiting.params, &waiting.effects, self.async_effect)
        })
    }

    /// Whether a call expression needs `yield*`.
    pub(crate) fn call_yields(&self, used: &Used, callee: &Waiting, site: CallSite<'_>) -> bool {
        if used.member.is_some() {
            self.may_wait(used, callee) || self.effect_is_now(&site.effects.row, site)
        } else {
            self.is_generator(used.function, callee)
        }
    }
}
