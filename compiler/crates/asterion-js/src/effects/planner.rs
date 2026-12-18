//! Reachability planner that finds all waiting copies a program uses (EFF-26).

use asterion_core::{Body, Expr, Function, Implementation, Member, Program, Ty};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::effects::index::{ChosenTypes, WaitingIndex};
use crate::effects::reach::{self, Found, Node, NodeId, Reached};
use crate::effects::rows::{self, SignatureInfo};
use crate::effects::waiting::{Mode, WaitEnv, Waiting, WaitingPlan};
use crate::effects::yields::{FunctionCopy, Recorded, Yields};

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
    let reached = planner.run();
    planner.finish(&reached)
}

struct MemberEntry<'program> {
    implementation: &'program Implementation,
    member: &'program Member,
}

/// A function or test whose plan reads whether an effect has a handler that waits.
#[derive(Clone, Copy)]
enum Reader {
    Function(ItemId),
    Test(usize),
}

struct Planner<'program> {
    program: &'program Program,
    index: WaitingIndex,
    functions: UnorderedMap<ItemId, &'program Function>,
    members: UnorderedMap<ItemId, Vec<MemberEntry<'program>>>,
    /// For each effect, what has to be looked at again when a handler of it turns out to wait.
    /// Only found when that first happens.
    readers: Option<UnorderedMap<ItemId, Vec<Reader>>>,
    found: Found,
    /// `main`, the tests, the top-level values, and what writes failures.
    roots: Vec<NodeId>,
    worklist: Vec<NodeId>,
    main_waiting: Option<(ItemId, Waiting)>,
}

impl<'program> Planner<'program> {
    fn new(program: &'program Program, async_effect: ItemId, waiting_effects: &[ItemId]) -> Self {
        let mut functions = UnorderedMap::default();
        for function in &program.functions {
            functions.insert(function.id, function);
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
        let mut index = index(program, async_effect);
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
            readers: None,
            found: Found::default(),
            roots: Vec::new(),
            worklist: Vec::new(),
            main_waiting,
        }
    }

    /// Looks at each copy once, and again only when an effect that its plan reads turns out to
    /// have a handler that waits. Only a handler in code that `main`, a test, or a top-level value
    /// reaches counts. The plain copies of the other functions come last (EFF-26). Returns what
    /// the output has.
    fn run(&mut self) -> Reached {
        self.seed_roots();
        loop {
            self.drain();
            let reached = self.found.reach(&self.roots);
            if self.learn(&reached) {
                continue;
            }
            let mut roots = self.roots.clone();
            for node in self.unused(&reached) {
                roots.push(self.add(&node));
            }
            self.drain();
            return self.found.reach(&roots);
        }
    }

    fn seed_roots(&mut self) {
        let mut roots: Vec<Node> = (0..self.program.tests.len()).map(Node::Test).collect();
        if let Some(start) = &self.program.main {
            let waiting = self
                .main_waiting
                .as_ref()
                .filter(|(id, _)| *id == start.function)
                .map_or_else(Waiting::default, |(_, waiting)| waiting.clone());
            roots.push(Node::Function(start.function, waiting));
            for failure in &start.failures {
                if failure.text.member.is_some() {
                    roots.push(Node::Trait(failure.text.function, Waiting::default()));
                } else {
                    roots.push(Node::Function(failure.text.function, Waiting::default()));
                }
            }
        }
        for value in &self.program.values {
            roots.push(Node::Function(*value, Waiting::default()));
        }
        self.roots = roots.iter().map(|node| self.add(node)).collect();
    }

    /// The plain copy of each function and trait function that `reached` misses, because the
    /// output has all of them.
    fn unused(&self, reached: &Reached) -> Vec<Node> {
        let mut unused = Vec::new();
        for function in &self.program.functions {
            if self.found.reached_copies(function.id, reached).is_empty() {
                unused.push(Node::Function(function.id, Waiting::default()));
            }
        }
        for declared in &self.program.traits {
            for wanted in &declared.functions {
                if self
                    .found
                    .reached_trait_copies(wanted.id, reached)
                    .is_empty()
                {
                    unused.push(Node::Trait(wanted.id, Waiting::default()));
                }
            }
        }
        unused
    }

    /// Adds the effects that reached clauses make wait, and queues again what reads them.
    /// Returns whether there was a new one.
    fn learn(&mut self, reached: &Reached) -> bool {
        let mut learned = Vec::new();
        for node in &reached.nodes {
            for id in self.found.handled(*node) {
                if self.index.waiting_handled.insert(*id) {
                    learned.push(*id);
                }
            }
        }
        if learned.is_empty() {
            return false;
        }
        let all = self
            .readers
            .get_or_insert_with(|| readers(self.program, &self.index));
        for id in &learned {
            let readers = all.get(id).map_or(&[][..], Vec::as_slice);
            for reader in readers {
                match *reader {
                    Reader::Function(function) => {
                        let copies = self.found.copies(function).map(|(_, node)| node);
                        self.worklist.extend(copies);
                    }
                    Reader::Test(position) => {
                        let (node, _) = self.found.find(&Node::Test(position));
                        self.worklist.push(node);
                    }
                }
            }
        }
        true
    }

    fn drain(&mut self) {
        while let Some(id) = self.worklist.pop() {
            let recorded = match self.found.node(id) {
                Some(Node::Function(function, waiting)) => self.visit_function(*function, waiting),
                Some(Node::Trait(wanted, waiting)) => self.visit_members(*wanted, waiting),
                Some(Node::Test(position)) => self.visit_test(*position),
                None => Recorded::default(),
            };
            let functions = recorded.functions.into_iter();
            let functions = functions.map(|copy| Node::Function(copy.id, copy.waiting));
            let traits = recorded.traits.into_iter();
            let traits = traits.map(|copy| Node::Trait(copy.id, copy.waiting));
            let uses = functions
                .chain(traits)
                .map(|node| self.add(&node))
                .collect();
            self.found.set(id, uses, recorded.handled);
        }
    }

    /// The number of `node`, queued if it is new.
    fn add(&mut self, node: &Node) -> NodeId {
        let (id, is_new) = self.found.find(node);
        if is_new {
            self.worklist.push(id);
        }
        id
    }

    fn visit_test(&self, position: usize) -> Recorded {
        let Some(test) = self.program.tests.get(position) else {
            return Recorded::default();
        };
        self.visit_body(&test.body, &WaitEnv::default(), Mode::Plain)
    }

    fn visit_function(&self, id: ItemId, waiting: &Waiting) -> Recorded {
        let Some(function) = self.functions.get(&id).copied() else {
            return Recorded::default();
        };
        let env = self.index.function_env(id, waiting);
        let mode = if self.index.is_generator(id, waiting) {
            Mode::Waiting
        } else {
            Mode::Plain
        };
        self.visit_body(&function.body, &env, mode)
    }

    fn visit_body(&self, body: &Body, env: &WaitEnv, mode: Mode) -> Recorded {
        let mut recorded = Recorded::default();
        drop(Yields::analyze(
            body,
            env,
            mode,
            &self.index,
            Some(&mut recorded),
        ));
        recorded
    }

    fn visit_members(&self, wanted: ItemId, waiting: &Waiting) -> Recorded {
        let mut recorded = Recorded::default();
        let entries = self.members.get(&wanted).map_or(&[][..], Vec::as_slice);
        for entry in entries {
            let shifted = self
                .index
                .member_waiting(entry.implementation, entry.member, waiting);
            let copy = FunctionCopy {
                id: entry.member.used.function,
                waiting: shifted,
            };
            if entry.member.used.member.is_some() {
                recorded.traits.push(copy);
            } else {
                recorded.functions.push(copy);
            }
        }
        recorded
    }

    fn finish(self, reached: &Reached) -> WaitingPlan {
        let mut function_copies = UnorderedMap::default();
        for function in &self.program.functions {
            let copies = self.found.reached_copies(function.id, reached);
            function_copies.insert(function.id, or_plain(copies));
        }
        let mut trait_copies = UnorderedMap::default();
        for declared in &self.program.traits {
            for wanted in &declared.functions {
                let copies = self.found.reached_trait_copies(wanted.id, reached);
                trait_copies.insert(wanted.id, or_plain(copies));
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

fn or_plain(copies: Vec<Waiting>) -> Vec<Waiting> {
    if copies.is_empty() {
        vec![Waiting::default()]
    } else {
        copies
    }
}

/// For each effect, the functions and tests whose plan reads whether it has a handler that waits.
fn readers(program: &Program, index: &WaitingIndex) -> UnorderedMap<ItemId, Vec<Reader>> {
    let mut readers: UnorderedMap<ItemId, Vec<Reader>> = UnorderedMap::default();
    for function in &program.functions {
        for effect in reach::effects_read(&function.body, index) {
            readers
                .or_default(effect)
                .push(Reader::Function(function.id));
        }
    }
    for (position, test) in program.tests.iter().enumerate() {
        for effect in reach::effects_read(&test.body, index) {
            readers.or_default(effect).push(Reader::Test(position));
        }
    }
    readers
}

/// The signatures of all functions and trait functions, and the types that implementations choose.
fn index(program: &Program, async_effect: ItemId) -> WaitingIndex {
    let mut functions = UnorderedMap::default();
    for function in &program.functions {
        let parameters = &function.type_parameters;
        let info = SignatureInfo::new(parameters, &function.body.effects, &function.needs);
        functions.insert(function.id, info);
    }
    let mut traits = UnorderedMap::default();
    for declared in &program.traits {
        for wanted in &declared.functions {
            let info = SignatureInfo::new(&wanted.type_parameters, &wanted.effects, &wanted.needs);
            traits.insert(wanted.id, info);
        }
    }
    let mut chosen = UnorderedMap::default();
    for implementation in &program.implementations {
        if !implementation.types.is_empty() {
            let types = ChosenTypes {
                type_parameters: implementation.type_parameters.clone(),
                types: implementation.types.clone(),
            };
            chosen.insert(implementation.id, types);
        }
    }
    let mut waiting_handled = UnorderedSet::default();
    waiting_handled.insert(async_effect);
    WaitingIndex {
        async_effect,
        functions,
        traits,
        waiting_handled,
        chosen,
    }
    .with_foreign(&program.foreign)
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
        mark_all(&mut index.functions, function.id, &direct);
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
    let Some(signature) = map.get(&id) else {
        return false;
    };
    if positions
        .iter()
        .all(|position| signature.uses_later(*position))
    {
        return false;
    }
    let mut signature = signature.clone();
    for position in positions {
        signature.mark_later(*position);
    }
    map.insert(id, signature);
    true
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
