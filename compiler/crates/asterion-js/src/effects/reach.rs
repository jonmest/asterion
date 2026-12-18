//! The copies that the plan has found, what each of them uses, and which of them the program can
//! reach (EFF-26).

use std::collections::BTreeMap;

use asterion_core::{Body, Expr, Ty};
use asterion_span::{ItemId, UnorderedMap};

use crate::effects::index::WaitingIndex;
use crate::effects::waiting::Waiting;

/// One copy of a function or trait function, or a test.
#[derive(Debug, Clone)]
pub(crate) enum Node {
    Function(ItemId, Waiting),
    Trait(ItemId, Waiting),
    Test(usize),
}

/// The number of a [`Node`] in [`Found`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NodeId(usize);

/// What looking at a copy found out the last time.
#[derive(Debug)]
struct Entry {
    node: Node,
    uses: Vec<NodeId>,
    /// The effects that a `handle` in it handles with a clause that waits.
    handled: Vec<ItemId>,
}

/// Every copy that was found so far, with what it used when it was looked at last.
#[derive(Default)]
pub(crate) struct Found {
    entries: Vec<Entry>,
    functions: UnorderedMap<ItemId, BTreeMap<Waiting, NodeId>>,
    traits: UnorderedMap<ItemId, BTreeMap<Waiting, NodeId>>,
    tests: UnorderedMap<usize, Option<NodeId>>,
}

/// The copies that some roots reach.
pub(crate) struct Reached {
    /// In the order in which they were reached.
    pub(crate) nodes: Vec<NodeId>,
    seen: Vec<bool>,
}

impl Reached {
    fn has(&self, id: NodeId) -> bool {
        self.seen.get(id.0).copied().unwrap_or(false)
    }
}

impl Found {
    /// The number of `node`, and whether it is new.
    pub(crate) fn find(&mut self, node: &Node) -> (NodeId, bool) {
        let next = NodeId(self.entries.len());
        let known = match node {
            Node::Function(id, waiting) => *self
                .functions
                .or_default(*id)
                .entry(waiting.clone())
                .or_insert(next),
            Node::Trait(id, waiting) => *self
                .traits
                .or_default(*id)
                .entry(waiting.clone())
                .or_insert(next),
            Node::Test(position) => *self.tests.or_default(*position).get_or_insert(next),
        };
        if known != next {
            return (known, false);
        }
        self.entries.push(Entry {
            node: node.clone(),
            uses: Vec::new(),
            handled: Vec::new(),
        });
        (next, true)
    }

    /// The copy or test with the number `id`.
    pub(crate) fn node(&self, id: NodeId) -> Option<&Node> {
        Some(&self.entries.get(id.0)?.node)
    }

    /// Replaces what `id` uses and which effects its clauses make wait.
    pub(crate) fn set(&mut self, id: NodeId, uses: Vec<NodeId>, handled: Vec<ItemId>) {
        if let Some(entry) = self.entries.get_mut(id.0) {
            entry.uses = uses;
            entry.handled = handled;
        }
    }

    /// The effects that a `handle` in `id` handles with a clause that waits.
    pub(crate) fn handled(&self, id: NodeId) -> &[ItemId] {
        self.entries.get(id.0).map_or(&[], |entry| &entry.handled)
    }

    /// The numbers of all copies of the function `id` that were found, in their order.
    pub(crate) fn copies(&self, id: ItemId) -> impl Iterator<Item = (&Waiting, NodeId)> {
        let copies = self.functions.get(&id).into_iter().flatten();
        copies.map(|(waiting, node)| (waiting, *node))
    }

    /// The numbers of all copies of the trait function `id` that were found, in their order.
    fn trait_copies(&self, id: ItemId) -> impl Iterator<Item = (&Waiting, NodeId)> {
        let copies = self.traits.get(&id).into_iter().flatten();
        copies.map(|(waiting, node)| (waiting, *node))
    }

    /// The copies of the function `id` that `reached` has, in their order.
    pub(crate) fn reached_copies(&self, id: ItemId, reached: &Reached) -> Vec<Waiting> {
        let copies = self.copies(id).filter(|(_, node)| reached.has(*node));
        copies.map(|(waiting, _)| waiting.clone()).collect()
    }

    /// The copies of the trait function `id` that `reached` has, in their order.
    pub(crate) fn reached_trait_copies(&self, id: ItemId, reached: &Reached) -> Vec<Waiting> {
        let copies = self.trait_copies(id).filter(|(_, node)| reached.has(*node));
        copies.map(|(waiting, _)| waiting.clone()).collect()
    }

    /// The copies that `roots` reach through what each copy uses.
    pub(crate) fn reach(&self, roots: &[NodeId]) -> Reached {
        let mut reached = Reached {
            nodes: Vec::new(),
            seen: vec![false; self.entries.len()],
        };
        let mut left: Vec<NodeId> = roots.iter().rev().copied().collect();
        while let Some(id) = left.pop() {
            let Some(seen) = reached.seen.get_mut(id.0) else {
                continue;
            };
            if *seen {
                continue;
            }
            *seen = true;
            reached.nodes.push(id);
            if let Some(entry) = self.entries.get(id.0) {
                left.extend(entry.uses.iter().rev());
            }
        }
        reached
    }
}

/// The effects whose handlers decide, through `WaitingIndex::effect_may_wait`, how `body` is
/// planned: those in the rows of its closures, in the types that its calls and function values
/// choose, and in the rows of the functions that it uses as values.
pub(crate) fn effects_read(body: &Body, index: &WaitingIndex) -> Vec<ItemId> {
    let mut found = Vec::new();
    for (_, expr) in body.expressions.iter() {
        if let Expr::Closure { effects, .. } = expr {
            collect(effects, &mut found);
        } else if let Expr::Call { used, .. } = expr {
            collect_all(&used.types, &mut found);
        } else if let Expr::Function(used) = expr {
            collect_all(&used.types, &mut found);
            if let Some(signature) = index.signature(used) {
                collect(&signature.effects, &mut found);
            }
        }
    }
    found
}

fn collect_all(types: &[Ty], found: &mut Vec<ItemId>) {
    for ty in types {
        collect(ty, found);
    }
}

fn collect(ty: &Ty, found: &mut Vec<ItemId>) {
    match ty {
        Ty::Effect { id, arguments, .. } => {
            if !found.contains(id) {
                found.push(*id);
            }
            collect_all(arguments, found);
        }
        Ty::Named { arguments, .. } => collect_all(arguments, found),
        Ty::Array(element) => collect(element, found),
        Ty::Tuple(items) | Ty::Row(items) => collect_all(items, found),
        Ty::Function {
            parameters,
            result,
            effects,
        } => {
            collect_all(parameters, found);
            collect(result, found);
            collect(effects, found);
        }
        Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Parameter(_)
        | Ty::Associated(_) => {}
    }
}
