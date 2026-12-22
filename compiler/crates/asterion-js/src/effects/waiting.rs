//! Waiting copy keys, environments, and the compiled waiting plan (EFF-26).
//!
//! A function is compiled to a generator when `Async` is in its row, when a row parameter in its
//! row waits at this copy, or when a named effect in its row is handled by a waiting clause here.
//! Each compiled copy is keyed by [`Waiting`]: its waiting row parameters and the indices of its
//! waiting named effects (excluding `Async`, which always waits).

use std::rc::Rc;

use asterion_core::{Body, Effects, Implementation, Member, Program, Ty, Used, VariableId};
use asterion_span::{ItemId, UnorderedMap};

use crate::effects::index::WaitingIndex;
use crate::effects::planner;
use crate::effects::rows::{self, ParamWait, RowWait, SignatureInfo};

/// Whether the enclosing JavaScript function is a generator that forwards waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Plain,
    Waiting,
}

impl Mode {
    /// Whether this mode forwards waits.
    pub(crate) fn is_waiting(self) -> bool {
        self == Self::Waiting
    }
}

/// How `resume` yields inside a paused handler clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResumeStyle {
    /// `yield value`, for `$.handle`.
    Plain,
    /// `yield $.resume(value)`, for `$.handleWaiting`.
    Tagged,
}

/// Which copy of the innermost enclosing closure (or the function root) is active.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) enum Branch {
    #[default]
    Root,
    Plain,
    Waiting,
}

/// How a closure is emitted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClosureKind {
    /// Only called plainly; emitted as an ordinary arrow function.
    Plain,
    /// May be called under plain or waiting handlers; emitted with `$.dual` if its waiting body
    /// yields.
    Dual,
    /// Row contains `Async`, so every caller uses `$.call`; emitted with `$.waiting`.
    Waiting,
}

/// Key of one compiled copy of a function or trait function.
///
/// Empty means no row parameter or named effect beyond `Async` adds waiting: the ordinary version.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Waiting {
    /// Non-`Never` row parameter states, sorted by `position` without duplicates.
    pub(crate) params: Vec<ParamWait>,
    /// Indices of waiting named effects in the item's `named_effects` (excluding `Async`), sorted
    /// without duplicates.
    pub(crate) effects: Vec<usize>,
}

impl Waiting {
    /// Whether this is the default, unspecialized copy.
    pub(crate) fn is_empty(&self) -> bool {
        self.params.is_empty() && self.effects.is_empty()
    }

    fn suffix(&self, non_empty_count: usize) -> String {
        if self.is_empty() {
            return String::new();
        }
        if non_empty_count <= 1 {
            return "$wait".to_owned();
        }
        let mut parts = Vec::with_capacity(self.params.len() + self.effects.len());
        for param in &self.params {
            parts.push(format!("p{}{}", param.position, param.wait.tag()));
        }
        for effect in &self.effects {
            parts.push(format!("e{effect}"));
        }
        format!("$wait_{}", parts.join("_"))
    }
}

/// Which version or pair of versions an unapplied function reference (`Expr::Function`) needs.
#[derive(Debug, Clone)]
pub(crate) enum ValueWaiting {
    /// Always called through one version (plain, or always-waiting via `Async`).
    One(Waiting),
    /// Called directly when no effect waits, or via `waiting` through `$.call` when one does.
    Pair { plain: Waiting, waiting: Waiting },
}

#[derive(Debug, Clone)]
struct NamedWait {
    name: String,
    wait: RowWait,
}

/// Waiting state active at one point inside a function or closure body. Code generation keeps one
/// for every place that it is inside of, so copies share what they have (`Rc`).
#[derive(Debug, Clone, Default)]
pub(crate) struct WaitEnv {
    parts: Rc<EnvParts>,
    branch: Branch,
}

#[derive(Debug, Clone, Default)]
struct EnvParts {
    params: Vec<NamedWait>,
    active_effects: Vec<Ty>,
    waiting_handlers: Vec<VariableId>,
}

impl WaitEnv {
    fn new(params: Vec<NamedWait>, active_effects: Vec<Ty>, branch: Branch) -> Self {
        Self {
            parts: Rc::new(EnvParts {
                params,
                active_effects,
                waiting_handlers: Vec::new(),
            }),
            branch,
        }
    }

    /// Root environment for `signature` compiled in copy `waiting`.
    pub(crate) fn for_signature(signature: &SignatureInfo, waiting: &Waiting) -> Self {
        let mut params = Vec::new();
        for param in &waiting.params {
            if let Some(name) = signature.type_parameters.get(param.position) {
                params.push(NamedWait {
                    name: name.clone(),
                    wait: param.wait,
                });
            }
        }
        let mut active_effects = Vec::new();
        for position in &waiting.effects {
            if let Some(effect) = signature.named_effects.get(*position) {
                active_effects.push(effect.clone());
            }
        }
        Self::new(params, active_effects, Branch::Root)
    }

    /// Which closure branch (or function root) this environment describes.
    pub(crate) fn branch(&self) -> Branch {
        self.branch
    }

    /// Waiting state of an enclosing row parameter named `name`.
    pub(crate) fn param_wait(&self, name: &str) -> RowWait {
        self.parts
            .params
            .iter()
            .find(|entry| entry.name == name)
            .map_or(RowWait::Never, |entry| entry.wait)
    }

    /// Whether a local handler variable's clauses can yield in this scope.
    pub(crate) fn is_handler_waiting(&self, handler: VariableId) -> bool {
        self.parts.waiting_handlers.contains(&handler)
    }

    /// Whether an enclosing named effect from `$handlers` waits in this scope.
    pub(crate) fn is_effect_active(&self, effect: &Ty) -> bool {
        self.parts.active_effects.iter().any(|item| item == effect)
    }

    /// Records a local `handle` variable whose clauses can yield in this scope.
    pub(crate) fn add_waiting_handler(&mut self, variable: VariableId) {
        if !self.is_handler_waiting(variable) {
            Rc::make_mut(&mut self.parts)
                .waiting_handlers
                .push(variable);
        }
    }

    /// Environment for the plain branch of a closure.
    pub(crate) fn closure_plain(&self) -> Self {
        let mut params = Vec::new();
        for entry in &self.parts.params {
            let wait = entry.wait.as_value();
            if wait != RowWait::Never {
                params.push(NamedWait {
                    name: entry.name.clone(),
                    wait,
                });
            }
        }
        Self::new(params, Vec::new(), Branch::Plain)
    }

    /// Environment for the waiting branch of a closure with `effects`.
    pub(crate) fn closure_waiting(&self, effects: &Ty, index: &WaitingIndex) -> Self {
        let mut params = Vec::new();
        for entry in &self.parts.params {
            let in_row = rows::has_param(effects, &entry.name);
            let wait = match entry.wait {
                RowWait::Never => RowWait::Never,
                RowWait::Later | RowWait::Now if in_row => RowWait::Now,
                RowWait::Later | RowWait::Now => RowWait::Later,
                RowWait::Always => RowWait::Always,
            };
            if wait != RowWait::Never {
                params.push(NamedWait {
                    name: entry.name.clone(),
                    wait,
                });
            }
        }
        let mut active_effects = Vec::new();
        for effect in rows::parts(effects) {
            if let Ty::Effect { id, .. } = effect
                && *id != index.async_effect
                && index.effect_may_wait(*id)
            {
                active_effects.push(effect.clone());
            }
        }
        Self::new(params, active_effects, Branch::Waiting)
    }
}

/// Call-site context shared across waiting queries.
#[derive(Clone, Copy)]
pub(crate) struct CallSite<'body> {
    pub(crate) body: &'body Body,
    pub(crate) effects: &'body Effects,
    pub(crate) env: &'body WaitEnv,
}

/// All waiting versions that a program needs, and the facts to select them at code generation.
#[derive(Debug)]
pub(crate) struct WaitingPlan {
    index: Option<WaitingIndex>,
    function_copies: UnorderedMap<ItemId, Vec<Waiting>>,
    trait_copies: UnorderedMap<ItemId, Vec<Waiting>>,
    plain: Vec<Waiting>,
    main: Option<(ItemId, Waiting)>,
}

impl WaitingPlan {
    /// Finds the waiting versions reachable from `main`, the tests, and the top-level values.
    pub(crate) fn new(program: &Program) -> Self {
        planner::build(program)
    }

    /// Assembles a finished plan from the planner.
    pub(crate) fn from_parts(
        index: Option<WaitingIndex>,
        function_copies: UnorderedMap<ItemId, Vec<Waiting>>,
        trait_copies: UnorderedMap<ItemId, Vec<Waiting>>,
        main: Option<(ItemId, Waiting)>,
    ) -> Self {
        Self {
            index,
            function_copies,
            trait_copies,
            plain: vec![Waiting::default()],
            main,
        }
    }

    /// The copy of `main` that the runtime calls.
    pub(crate) fn main_waiting(&self, id: ItemId) -> Waiting {
        self.main
            .as_ref()
            .filter(|(main, _)| *main == id)
            .map_or_else(Waiting::default, |(_, waiting)| waiting.clone())
    }

    /// The underlying index, or `None` when the program has no standard `Async` effect.
    pub(crate) fn index(&self) -> Option<&WaitingIndex> {
        self.index.as_ref()
    }

    /// The standard `Async` effect identifier, if present in the program.
    pub(crate) fn async_effect(&self) -> Option<ItemId> {
        self.index.as_ref().map(|index| index.async_effect)
    }

    /// The versions to emit for a function, in canonical order.
    pub(crate) fn function_versions(&self, id: ItemId) -> &[Waiting] {
        self.function_copies
            .get(&id)
            .map_or(&self.plain, Vec::as_slice)
    }

    /// The versions to emit on implementation objects for a trait function, in canonical order.
    pub(crate) fn trait_versions(&self, id: ItemId) -> &[Waiting] {
        self.trait_copies
            .get(&id)
            .map_or(&self.plain, Vec::as_slice)
    }

    /// Root environment for compiling `id` in `waiting`.
    pub(crate) fn function_env(&self, id: ItemId, waiting: &Waiting) -> WaitEnv {
        self.index
            .as_ref()
            .map_or_else(WaitEnv::default, |index| index.function_env(id, waiting))
    }

    /// Whether this compiled version of a function is a JavaScript generator.
    pub(crate) fn is_generator(&self, id: ItemId, waiting: &Waiting) -> bool {
        self.index
            .as_ref()
            .is_some_and(|index| index.is_generator(id, waiting))
    }

    /// Whether the function or trait member referred to by `used` can be a generator.
    pub(crate) fn may_wait(&self, used: &Used, waiting: &Waiting) -> bool {
        self.index
            .as_ref()
            .is_some_and(|index| index.may_wait(used, waiting))
    }

    /// Computes the copy key for a call at `site`.
    pub(crate) fn call_waiting(&self, used: &Used, site: CallSite<'_>) -> Waiting {
        self.index
            .as_ref()
            .map_or_else(Waiting::default, |index| index.call_waiting(used, site))
    }

    /// Computes the copy key or plain/waiting pair for an unapplied function reference.
    pub(crate) fn value_waiting(&self, used: &Used, env: &WaitEnv) -> ValueWaiting {
        self.index.as_ref().map_or_else(
            || ValueWaiting::One(Waiting::default()),
            |index| index.value_waiting(used, env),
        )
    }

    /// Translates a trait function copy key to an implementation member's target copy key.
    pub(crate) fn member_waiting(
        &self,
        implementation: &Implementation,
        member: &Member,
        waiting: &Waiting,
    ) -> Waiting {
        self.index.as_ref().map_or_else(Waiting::default, |index| {
            index.member_waiting(implementation, member, waiting)
        })
    }

    /// How a closure with `effects` is emitted inside `env`.
    pub(crate) fn closure_kind(&self, effects: &Ty, env: &WaitEnv) -> ClosureKind {
        self.index
            .as_ref()
            .map_or(ClosureKind::Plain, |index| index.closure_kind(effects, env))
    }

    /// Environment for the waiting branch of a closure with `effects`.
    pub(crate) fn closure_waiting(&self, effects: &Ty, env: &WaitEnv) -> WaitEnv {
        self.index.as_ref().map_or_else(WaitEnv::default, |index| {
            env.closure_waiting(effects, index)
        })
    }

    /// Whether a call expression needs `yield*`.
    pub(crate) fn call_yields(&self, used: &Used, callee: &Waiting, site: CallSite<'_>) -> bool {
        self.index
            .as_ref()
            .is_some_and(|index| index.call_yields(used, callee, site))
    }

    /// Whether `site.effects.row` can wait right now at `site`.
    pub(crate) fn effects_are_now(&self, site: CallSite<'_>) -> bool {
        self.index
            .as_ref()
            .is_some_and(|index| index.effect_is_now(&site.effects.row, site))
    }

    /// The JavaScript name of this version of a function.
    pub(crate) fn function_name(
        &self,
        functions: &UnorderedMap<ItemId, String>,
        id: ItemId,
        waiting: &Waiting,
    ) -> String {
        let base = functions.get(&id).map_or("undefined", String::as_str);
        let extra = count_extra(self.function_versions(id));
        format!("{base}{}", waiting.suffix(extra))
    }

    /// The property name of this version of a trait member on an implementation object.
    pub(crate) fn member_name(&self, wanted: ItemId, member: &str, waiting: &Waiting) -> String {
        let extra = count_extra(self.trait_versions(wanted));
        format!("{member}{}", waiting.suffix(extra))
    }
}

fn count_extra(versions: &[Waiting]) -> usize {
    versions
        .iter()
        .filter(|version| !version.is_empty())
        .count()
}

/// Calls a function value or operation through `$.call`, checking the waiting mark at run time.
pub(crate) fn call_through(function: &str, arguments: &str, mark: &str) -> String {
    if arguments.is_empty() {
        format!("yield* $.call{mark}({function})")
    } else {
        format!("yield* $.call{mark}({function}, {arguments})")
    }
}
