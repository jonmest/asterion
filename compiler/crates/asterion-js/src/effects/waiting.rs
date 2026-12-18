//! Functions and expressions that can wait with `Async` (EFF-26).
//!
//! A function whose effects include `Async` is compiled to a generator. A function with a row
//! variable is compiled once for each combination of row parameters that includes `Async` at its
//! uses, and calls pick the matching copy.

use std::collections::BTreeSet;

use asterion_core::{Body, Effects, Expr, Function, Member, Program, TraitFunction, Ty, Used};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

/// Whether the enclosing JavaScript function is a generator that forwards `Async` waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Plain,
    Waiting,
}

impl Mode {
    /// Whether this mode forwards `Async` waits.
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

/// Which row parameters of a function or trait function include `Async`, sorted without duplicates.
/// Empty means none of them do, which is the ordinary version of the function.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Waiting(Vec<usize>);

impl Waiting {
    /// Finds which type arguments in `types` are rows that include `Async` under `names`.
    pub(crate) fn from_types(types: &[Ty], names: &[&str], async_effect: Option<ItemId>) -> Self {
        let Some(async_effect) = async_effect else {
            return Self::default();
        };
        let mut positions = Vec::new();
        for (position, ty) in types.iter().enumerate() {
            if row_waits(ty, names, Some(async_effect)) {
                positions.push(position);
            }
        }
        Self(positions)
    }

    /// The names of the type parameters at the waiting positions.
    pub(crate) fn names<'program>(&self, parameters: &'program [String]) -> Vec<&'program str> {
        let mut names = Vec::new();
        for position in &self.0 {
            if let Some(name) = parameters.get(*position) {
                names.push(name.as_str());
            }
        }
        names
    }

    /// Translates the waiting positions of a trait function (whose `Self` is at 0) to the positions
    /// of an implementation member that has `outer` enclosing type parameters.
    pub(crate) fn for_member(&self, outer: usize) -> Self {
        let mut shifted = Vec::new();
        for position in &self.0 {
            if let Some(inner) = position.checked_sub(1) {
                shifted.push(outer + inner);
            }
        }
        Self(shifted)
    }

    fn suffix(&self, non_empty_count: usize) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        if non_empty_count <= 1 {
            return "$wait".to_owned();
        }
        let parts: Vec<_> = self.0.iter().map(usize::to_string).collect();
        format!("$wait_{}", parts.join("_"))
    }
}

/// All waiting versions that a program needs, and which of them are generators.
#[derive(Debug)]
pub(crate) struct WaitingPlan {
    async_effect: Option<ItemId>,
    function_copies: UnorderedMap<ItemId, Vec<Waiting>>,
    trait_copies: UnorderedMap<ItemId, Vec<Waiting>>,
    generators: UnorderedSet<(ItemId, Waiting)>,
    waiting_traits: UnorderedSet<(ItemId, Waiting)>,
    plain: Vec<Waiting>,
}

impl WaitingPlan {
    /// Finds the waiting versions reachable from `main`, the tests, and the top-level values.
    pub(crate) fn new(program: &Program) -> Self {
        let plain = vec![Waiting::default()];
        let Some(async_effect) = program.async_effect else {
            return Self {
                async_effect: None,
                function_copies: UnorderedMap::default(),
                trait_copies: UnorderedMap::default(),
                generators: UnorderedSet::default(),
                waiting_traits: UnorderedSet::default(),
                plain,
            };
        };
        let mut planner = Planner::new(program, async_effect);
        planner.run();
        planner.finish(plain)
    }

    /// The `Async` effect of `std/async`, if present.
    pub(crate) fn async_effect(&self) -> Option<ItemId> {
        self.async_effect
    }

    /// Whether `ty` is the standard `Async` effect.
    pub(crate) fn is_async_effect(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Effect { id, .. } if Some(*id) == self.async_effect)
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

    /// Whether this compiled version of a function is a JavaScript generator.
    pub(crate) fn is_generator(&self, id: ItemId, waiting: &Waiting) -> bool {
        self.generators.contains(&(id, waiting.clone()))
    }

    /// Whether the function or trait member referred to by `used` can be a generator.
    pub(crate) fn may_wait(&self, used: &Used, waiting: &Waiting) -> bool {
        if used.member.is_some() {
            self.waiting_traits
                .contains(&(used.function, waiting.clone()))
        } else {
            self.is_generator(used.function, waiting)
        }
    }

    /// Whether a call expression needs `yield*`.
    pub(crate) fn call_yields(
        &self,
        used: &Used,
        callee_waiting: &Waiting,
        effects: &Effects,
        names: &[&str],
    ) -> bool {
        if used.member.is_some() {
            row_waits(&effects.row, names, self.async_effect)
        } else {
            self.is_generator(used.function, callee_waiting)
        }
    }

    /// The JavaScript name of this version of a function.
    pub(crate) fn function_name(
        &self,
        functions: &UnorderedMap<ItemId, String>,
        id: ItemId,
        waiting: &Waiting,
    ) -> String {
        let base = functions.get(&id).map_or("undefined", String::as_str);
        let versions = self.function_versions(id);
        let extra = versions
            .iter()
            .filter(|version| !version.0.is_empty())
            .count();
        format!("{base}{}", waiting.suffix(extra))
    }

    /// The property name of this version of a trait member on an implementation object.
    pub(crate) fn member_name(&self, wanted: ItemId, member: &str, waiting: &Waiting) -> String {
        let versions = self.trait_versions(wanted);
        let extra = versions
            .iter()
            .filter(|version| !version.0.is_empty())
            .count();
        format!("{member}{}", waiting.suffix(extra))
    }
}

/// An item waiting to be scanned for the copies it uses.
enum Work {
    Function(ItemId, Waiting),
    Trait(ItemId, Waiting),
}

struct Planner<'program> {
    program: &'program Program,
    async_effect: ItemId,
    functions: UnorderedMap<ItemId, &'program Function>,
    members: UnorderedMap<ItemId, Vec<&'program Member>>,
    function_sets: UnorderedMap<ItemId, BTreeSet<Waiting>>,
    trait_sets: UnorderedMap<ItemId, BTreeSet<Waiting>>,
    worklist: Vec<Work>,
}

impl<'program> Planner<'program> {
    fn new(program: &'program Program, async_effect: ItemId) -> Self {
        let mut functions = UnorderedMap::default();
        for function in &program.functions {
            functions.insert(function.id, function);
        }
        let mut members: UnorderedMap<ItemId, Vec<&'program Member>> = UnorderedMap::default();
        for implementation in &program.implementations {
            for member in &implementation.functions {
                members.or_default(member.wanted).push(member);
            }
        }
        Self {
            program,
            async_effect,
            functions,
            members,
            function_sets: UnorderedMap::default(),
            trait_sets: UnorderedMap::default(),
            worklist: Vec::new(),
        }
    }

    fn run(&mut self) {
        for test in &self.program.tests {
            self.visit_body(&test.body, &[]);
        }
        if let Some(start) = &self.program.main {
            self.add_function(start.function, Waiting::default());
            for failure in &start.failures {
                self.visit_used(&failure.text, &[]);
            }
        }
        for value in &self.program.values {
            self.add_function(*value, Waiting::default());
        }
        self.drain();
        for function in &self.program.functions {
            if self.function_sets.get(&function.id).is_none() {
                self.add_function(function.id, Waiting::default());
            }
        }
        for declared in &self.program.traits {
            for wanted in &declared.functions {
                if self.trait_sets.get(&wanted.id).is_none() {
                    self.add_trait(wanted.id, Waiting::default());
                }
            }
        }
        self.drain();
    }

    fn drain(&mut self) {
        while let Some(item) = self.worklist.pop() {
            match item {
                Work::Function(id, waiting) => {
                    if let Some(function) = self.functions.get(&id).copied() {
                        let names = waiting.names(&function.type_parameters);
                        self.visit_body(&function.body, &names);
                    }
                }
                Work::Trait(wanted, waiting) => self.visit_members(wanted, &waiting),
            }
        }
    }

    fn visit_members(&mut self, wanted: ItemId, waiting: &Waiting) {
        let members = self.members.get(&wanted).cloned().unwrap_or_default();
        for member in members {
            let shifted = waiting.for_member(member.used.types.len());
            if member.used.member.is_some() {
                self.add_trait(member.used.function, shifted);
            } else {
                self.add_function(member.used.function, shifted);
            }
        }
    }

    fn visit_body(&mut self, body: &Body, names: &[&str]) {
        for (_, expr) in body.expressions.iter() {
            if let Expr::Call { used, .. } | Expr::Function(used) = expr {
                self.visit_used(used, names);
            }
        }
    }

    fn visit_used(&mut self, used: &Used, names: &[&str]) {
        let waiting = Waiting::from_types(&used.types, names, Some(self.async_effect));
        if used.member.is_some() {
            self.add_trait(used.function, waiting);
        } else {
            self.add_function(used.function, waiting);
        }
    }

    fn add_function(&mut self, id: ItemId, waiting: Waiting) {
        let set = self.function_sets.or_default(id);
        if set.insert(waiting.clone()) {
            self.worklist.push(Work::Function(id, waiting));
        }
    }

    fn add_trait(&mut self, id: ItemId, waiting: Waiting) {
        let set = self.trait_sets.or_default(id);
        if set.insert(waiting.clone()) {
            self.worklist.push(Work::Trait(id, waiting));
        }
    }

    fn finish(self, plain: Vec<Waiting>) -> WaitingPlan {
        let mut result = WaitingPlan {
            async_effect: Some(self.async_effect),
            function_copies: UnorderedMap::default(),
            trait_copies: UnorderedMap::default(),
            generators: UnorderedSet::default(),
            waiting_traits: UnorderedSet::default(),
            plain,
        };
        for function in &self.program.functions {
            self.record_function(function, &mut result);
        }
        for declared in &self.program.traits {
            for wanted in &declared.functions {
                self.record_trait(wanted, &mut result);
            }
        }
        result
    }

    fn record_function(&self, function: &Function, plan: &mut WaitingPlan) {
        let versions = copies_for(&self.function_sets, function.id, &plan.plain);
        for version in &versions {
            let names = version.names(&function.type_parameters);
            if row_waits(&function.body.effects, &names, Some(self.async_effect)) {
                plan.generators.insert((function.id, version.clone()));
            }
        }
        plan.function_copies.insert(function.id, versions);
    }

    fn record_trait(&self, wanted: &TraitFunction, plan: &mut WaitingPlan) {
        let versions = copies_for(&self.trait_sets, wanted.id, &plan.plain);
        for version in &versions {
            let names = version.names(&wanted.type_parameters);
            if row_waits(&wanted.effects, &names, Some(self.async_effect)) {
                plan.waiting_traits.insert((wanted.id, version.clone()));
            }
        }
        plan.trait_copies.insert(wanted.id, versions);
    }
}

fn copies_for(
    sets: &UnorderedMap<ItemId, BTreeSet<Waiting>>,
    id: ItemId,
    plain: &[Waiting],
) -> Vec<Waiting> {
    sets.get(&id)
        .map_or_else(|| plain.to_vec(), |set| set.iter().cloned().collect())
}

/// Whether `ty` is a row or row parameter that includes `Async` under `names`.
pub(crate) fn row_waits(ty: &Ty, names: &[&str], async_effect: Option<ItemId>) -> bool {
    let Some(async_effect) = async_effect else {
        return false;
    };
    match ty {
        Ty::Effect { id, .. } => *id == async_effect,
        Ty::Parameter(name) => names.contains(&name.as_str()),
        Ty::Row(effects) => effects
            .iter()
            .any(|effect| row_waits(effect, names, Some(async_effect))),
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

/// Calls a function value or operation through `$.call`, checking the waiting mark at run time.
pub(crate) fn call_through(function: &str, arguments: &str) -> String {
    if arguments.is_empty() {
        format!("yield* $.call({function})")
    } else {
        format!("yield* $.call({function}, {arguments})")
    }
}
