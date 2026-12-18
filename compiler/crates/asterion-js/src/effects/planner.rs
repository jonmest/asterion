//! Reachability planner that finds all waiting copies a program uses (EFF-26).

use std::collections::BTreeSet;

use asterion_core::{Body, Expr, Function, Implementation, Member, Program, Ty};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::effects::index::WaitingIndex;
use crate::effects::rows::{self, SignatureInfo};
use crate::effects::waiting::{Mode, WaitEnv, Waiting, WaitingPlan};
use crate::effects::yields::{Recorded, Yields};

/// Builds the [`WaitingPlan`] for `program`.
pub(crate) fn build(program: &Program) -> WaitingPlan {
    let Some(async_effect) = program.async_effect else {
        return WaitingPlan::from_parts(
            None,
            UnorderedMap::default(),
            UnorderedMap::default(),
            None,
        );
    };
    let mut planner = Planner::new(program, async_effect, &program.waiting_effects);
    planner.run();
    planner.finish()
}

enum Work {
    Function(ItemId, Waiting),
    Trait(ItemId, Waiting),
}

#[derive(Clone, Copy)]
struct MemberEntry<'program> {
    implementation: &'program Implementation,
    member: &'program Member,
}

struct Planner<'program> {
    program: &'program Program,
    index: WaitingIndex,
    functions: UnorderedMap<ItemId, &'program Function>,
    members: UnorderedMap<ItemId, Vec<MemberEntry<'program>>>,
    function_sets: UnorderedMap<ItemId, BTreeSet<Waiting>>,
    trait_sets: UnorderedMap<ItemId, BTreeSet<Waiting>>,
    worklist: Vec<Work>,
    main_waiting: Option<(ItemId, Waiting)>,
}

impl<'program> Planner<'program> {
    fn new(program: &'program Program, async_effect: ItemId, waiting_effects: &[ItemId]) -> Self {
        let mut functions = UnorderedMap::default();
        let mut function_sigs = UnorderedMap::default();
        for function in &program.functions {
            functions.insert(function.id, function);
            let info = SignatureInfo::new(&function.type_parameters, &function.body.effects);
            function_sigs.insert(function.id, info);
        }
        let mut trait_sigs = UnorderedMap::default();
        for declared in &program.traits {
            for wanted in &declared.functions {
                let info = SignatureInfo::new(&wanted.type_parameters, &wanted.effects);
                trait_sigs.insert(wanted.id, info);
            }
        }
        let mut members: UnorderedMap<ItemId, Vec<MemberEntry<'program>>> = UnorderedMap::default();
        for implementation in &program.implementations {
            for member in &implementation.functions {
                members.or_default(member.wanted).push(MemberEntry {
                    implementation,
                    member,
                });
            }
        }
        let mut index = WaitingIndex {
            async_effect,
            functions: function_sigs,
            traits: trait_sigs,
            waiting_handled: UnorderedSet::default(),
        };
        index.waiting_handled.insert(async_effect);
        let main_waiting = main_waiting(program, &index, waiting_effects);
        if main_waiting
            .as_ref()
            .is_some_and(|(_, waiting)| !waiting.is_empty())
        {
            for effect in waiting_effects {
                index.waiting_handled.insert(*effect);
            }
        }
        compute_later_params(program, &mut index);
        Self {
            program,
            index,
            functions,
            members,
            function_sets: UnorderedMap::default(),
            trait_sets: UnorderedMap::default(),
            worklist: Vec::new(),
            main_waiting,
        }
    }

    fn run(&mut self) {
        // Re-scan from scratch whenever a newly discovered waiting handler widens what closures or
        // function values can do, so no stale copies remain.
        loop {
            self.function_sets = UnorderedMap::default();
            self.trait_sets = UnorderedMap::default();
            let before_handled = self.index.waiting_handled.len();
            self.seed_roots();
            self.drain();
            self.add_unused();
            self.drain();
            if self.index.waiting_handled.len() == before_handled {
                break;
            }
        }
    }

    fn seed_roots(&mut self) {
        let root_env = WaitEnv::default();
        for test in &self.program.tests {
            self.visit_body(&test.body, &root_env, Mode::Plain);
        }
        if let Some(start) = &self.program.main {
            let waiting = self
                .main_waiting
                .as_ref()
                .filter(|(id, _)| *id == start.function)
                .map_or_else(Waiting::default, |(_, waiting)| waiting.clone());
            self.add_function(start.function, waiting);
            for failure in &start.failures {
                if failure.text.member.is_some() {
                    self.add_trait(failure.text.function, Waiting::default());
                } else {
                    self.add_function(failure.text.function, Waiting::default());
                }
            }
        }
        for value in &self.program.values {
            self.add_function(*value, Waiting::default());
        }
    }

    fn add_unused(&mut self) {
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
    }

    fn drain(&mut self) {
        while let Some(item) = self.worklist.pop() {
            match item {
                Work::Function(id, waiting) => self.visit_function(id, &waiting),
                Work::Trait(wanted, waiting) => self.visit_members(wanted, &waiting),
            }
        }
    }

    fn visit_function(&mut self, id: ItemId, waiting: &Waiting) {
        let Some(function) = self.functions.get(&id).copied() else {
            return;
        };
        let env = self.index.function_env(id, waiting);
        let mode = if self.index.is_generator(id, waiting) {
            Mode::Waiting
        } else {
            Mode::Plain
        };
        self.visit_body(&function.body, &env, mode);
    }

    fn visit_body(&mut self, body: &Body, env: &WaitEnv, mode: Mode) {
        let mut recorded = Recorded::default();
        drop(Yields::analyze(
            body,
            env,
            mode,
            &self.index,
            Some(&mut recorded),
        ));
        self.apply(recorded);
    }

    fn visit_members(&mut self, wanted: ItemId, waiting: &Waiting) {
        let entries = self.members.get(&wanted).cloned().unwrap_or_default();
        for entry in entries {
            let shifted = self
                .index
                .member_waiting(entry.implementation, entry.member, waiting);
            if entry.member.used.member.is_some() {
                self.add_trait(entry.member.used.function, shifted);
            } else {
                self.add_function(entry.member.used.function, shifted);
            }
        }
    }

    fn apply(&mut self, recorded: Recorded) {
        for id in recorded.handled {
            self.index.waiting_handled.insert(id);
        }
        for copy in recorded.functions {
            self.add_function(copy.id, copy.waiting);
        }
        for copy in recorded.traits {
            self.add_trait(copy.id, copy.waiting);
        }
    }

    fn add_function(&mut self, id: ItemId, waiting: Waiting) {
        if self.function_sets.or_default(id).insert(waiting.clone()) {
            self.worklist.push(Work::Function(id, waiting));
        }
    }

    fn add_trait(&mut self, id: ItemId, waiting: Waiting) {
        if self.trait_sets.or_default(id).insert(waiting.clone()) {
            self.worklist.push(Work::Trait(id, waiting));
        }
    }

    fn finish(self) -> WaitingPlan {
        let mut function_copies = UnorderedMap::default();
        for function in &self.program.functions {
            function_copies.insert(function.id, copies_for(&self.function_sets, function.id));
        }
        let mut trait_copies = UnorderedMap::default();
        for declared in &self.program.traits {
            for wanted in &declared.functions {
                trait_copies.insert(wanted.id, copies_for(&self.trait_sets, wanted.id));
            }
        }
        WaitingPlan::from_parts(
            Some(self.index),
            function_copies,
            trait_copies,
            self.main_waiting,
        )
    }
}

/// The waiting copy of `main` when any of its real system handlers must wait (PRG-11, PRG-13,
/// PRG-16).
fn main_waiting(
    program: &Program,
    index: &WaitingIndex,
    waiting_effects: &[ItemId],
) -> Option<(ItemId, Waiting)> {
    let start = program.main.as_ref()?;
    let signature = index.functions.get(&start.function)?;
    let effects: Vec<usize> = signature
        .named_effects
        .iter()
        .enumerate()
        .filter_map(|(position, effect)| {
            if let Ty::Effect { id, .. } = effect
                && waiting_effects.contains(id)
            {
                Some(position)
            } else {
                None
            }
        })
        .collect();
    if effects.is_empty() {
        return None;
    }
    Some((
        start.function,
        Waiting {
            params: Vec::new(),
            effects,
        },
    ))
}

fn copies_for(sets: &UnorderedMap<ItemId, BTreeSet<Waiting>>, id: ItemId) -> Vec<Waiting> {
    sets.get(&id).map_or_else(
        || vec![Waiting::default()],
        |set| set.iter().cloned().collect(),
    )
}

/// Finds which type parameters can affect closures or function values.
fn compute_later_params(program: &Program, index: &mut WaitingIndex) {
    for function in &program.functions {
        let mut direct = Vec::new();
        for (_, expr) in function.body.expressions.iter() {
            if let Expr::Closure { effects, .. } = expr {
                collect_params(effects, &function.type_parameters, &mut direct);
            } else if let Expr::Function(used) = expr {
                collect_all_params(&used.types, &function.type_parameters, &mut direct);
            }
        }
        if let Some(signature) = index.functions.get(&function.id).cloned() {
            let mut updated = signature;
            for position in direct {
                updated.mark_later(position);
            }
            index.functions.insert(function.id, updated);
        }
    }
    propagate_later_params(program, index);
}

fn propagate_later_params(program: &Program, index: &mut WaitingIndex) {
    let mut changed = true;
    while changed {
        changed = false;
        for function in &program.functions {
            changed |= propagate_function(function, index);
        }
        for implementation in &program.implementations {
            for member in &implementation.functions {
                changed |= propagate_member(member, index);
            }
        }
    }
}

fn propagate_function(function: &Function, index: &mut WaitingIndex) -> bool {
    let mut found = Vec::new();
    for (_, expr) in function.body.expressions.iter() {
        let Expr::Call { used, .. } = expr else {
            continue;
        };
        let Some(callee) = index.signature(used) else {
            continue;
        };
        for (callee_pos, ty) in used.types.iter().enumerate() {
            if callee.uses_later(callee_pos) {
                collect_params(ty, &function.type_parameters, &mut found);
            }
        }
    }
    mark_all(&mut index.functions, function.id, &found)
}

fn propagate_member(member: &Member, index: &mut WaitingIndex) -> bool {
    let Some(target) = index.signature(&member.used) else {
        return false;
    };
    let outer = member.used.types.len();
    let mut found = Vec::new();
    for position in &target.later_params {
        if let Some(inner) = position.checked_sub(outer) {
            found.push(1 + inner);
        }
    }
    mark_all(&mut index.traits, member.wanted, &found)
}

fn mark_all(
    map: &mut UnorderedMap<ItemId, SignatureInfo>,
    id: ItemId,
    positions: &[usize],
) -> bool {
    if positions.is_empty() {
        return false;
    }
    let Some(mut signature) = map.get(&id).cloned() else {
        return false;
    };
    let mut changed = false;
    for position in positions {
        changed |= signature.mark_later(*position);
    }
    if changed {
        map.insert(id, signature);
    }
    changed
}

fn collect_all_params(types: &[Ty], parameters: &[String], found: &mut Vec<usize>) {
    for ty in types {
        collect_params(ty, parameters, found);
    }
}

fn collect_params(ty: &Ty, parameters: &[String], found: &mut Vec<usize>) {
    for (position, name) in parameters.iter().enumerate() {
        if rows::has_param(ty, name) {
            rows::insert_sorted(found, position);
        }
    }
}
