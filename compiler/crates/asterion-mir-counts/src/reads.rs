//! The reads, loops, and borrowed field reads of a function, numbered in the order of the check of
//! MIR (ARC-14).

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::Value;
use asterion_mir::blocks;
use asterion_mir::{Block, Local, LocalId, Statement};

use crate::reuse::Definition;

/// The first and last positions of a loop body.
pub(crate) struct LoopRange {
    /// The first position.
    pub(crate) start: u32,
    /// The last position.
    pub(crate) end: u32,
}

/// A borrowed read whose count was removed, and the locals it was read through.
pub(crate) struct BorrowedUse {
    /// The local that holds the borrowed value.
    pub(crate) local: LocalId,
    /// The locals whose fields it was read through.
    pub(crate) ancestors: BTreeSet<LocalId>,
}

/// What a structural scan of a function finds.
pub(crate) struct Reads {
    /// Where each local is read.
    pub(crate) positions: BTreeMap<LocalId, Vec<u32>>,
    /// The loops of the function.
    pub(crate) loops: Vec<LoopRange>,
    /// The borrowed reads whose counts were removed.
    pub(crate) borrowed: Vec<BorrowedUse>,
}

/// Scans a function for reads, loops, and borrowed reads.
pub(crate) fn scan(
    body: &Block,
    locals: &[Local],
    definitions: &BTreeMap<LocalId, Definition>,
    set_targets: &BTreeSet<LocalId>,
) -> Reads {
    let mut scan = Scan {
        next: 0,
        reads: BTreeMap::new(),
        loops: Vec::new(),
        owned: BTreeSet::new(),
        fields: BTreeMap::new(),
    };
    scan.block(body);
    let borrowed = borrowed_locals(&scan.fields, &scan.owned, locals, definitions, set_targets);
    Reads {
        positions: scan.reads,
        loops: scan.loops,
        borrowed,
    }
}

/// A borrowed field read that has no `Dup`, with the locals whose objects it was read through.
fn borrowed_locals(
    fields: &BTreeMap<LocalId, LocalId>,
    owned: &BTreeSet<LocalId>,
    locals: &[Local],
    definitions: &BTreeMap<LocalId, Definition>,
    set_targets: &BTreeSet<LocalId>,
) -> Vec<BorrowedUse> {
    let mut borrowed = Vec::new();
    for local in fields.keys() {
        if owned.contains(local) || !counted(locals, *local) {
            continue;
        }
        let mut ancestors = BTreeSet::new();
        let mut left = vec![*local];
        while let Some(current) = left.pop() {
            match definitions.get(&current) {
                Some(Definition::Field { base }) => {
                    if ancestors.insert(*base) && !set_targets.contains(base) {
                        left.push(*base);
                    }
                }
                Some(Definition::Copy(source)) => {
                    if ancestors.insert(*source) && !set_targets.contains(source) {
                        left.push(*source);
                    }
                }
                None => {}
            }
        }
        borrowed.push(BorrowedUse {
            local: *local,
            ancestors,
        });
    }
    borrowed
}

/// Whether a local holds objects.
fn counted(locals: &[Local], local: LocalId) -> bool {
    usize::try_from(local.0)
        .ok()
        .and_then(|position| locals.get(position))
        .is_some_and(|local| local.class.is_counted())
}

/// The scan that numbers the statements and finds reads, loops, owned field reads, and field
/// reads.
struct Scan {
    next: u32,
    reads: BTreeMap<LocalId, Vec<u32>>,
    loops: Vec<LoopRange>,
    /// Field reads followed directly by `Dup`, which own a reference on every way from there.
    owned: BTreeSet<LocalId>,
    fields: BTreeMap<LocalId, LocalId>,
}

impl Scan {
    fn block(&mut self, Block(statements): &Block) {
        let mut field: Option<LocalId> = None;
        for statement in statements {
            let position = self.next;
            self.next = self.next.saturating_add(1);
            for local in read_locals(statement) {
                self.reads.entry(local).or_default().push(position);
            }
            if let Statement::Let(local, Value::Field(base, _)) = statement {
                self.fields.insert(*local, *base);
                field = Some(*local);
            } else {
                if let Statement::Dup(local) = statement
                    && field == Some(*local)
                {
                    self.owned.insert(*local);
                }
                field = None;
            }
            if let Statement::Loop(_, body) = statement {
                let start = self.next;
                self.block(body);
                let end = self.next.saturating_sub(1);
                self.loops.push(LoopRange { start, end });
            }
            for inner in blocks::inner_blocks(statement) {
                if !matches!(statement, Statement::Loop(..)) {
                    self.block(inner);
                }
            }
        }
    }
}

/// The locals that a statement reads.
fn read_locals(statement: &Statement) -> Vec<LocalId> {
    match statement {
        Statement::Let(_, value) => blocks::locals_read(value),
        Statement::Set(_, value)
        | Statement::SetGlobal(_, value)
        | Statement::Return(value)
        | Statement::Panic(value)
        | Statement::Dup(value)
        | Statement::Drop(value)
        | Statement::Switch { value, .. } => vec![*value],
        Statement::SetField { object, value, .. } => vec![*object, *value],
        Statement::If { condition, .. } => vec![*condition],
        Statement::Unwind { value, signal } | Statement::Stopped { value, signal, .. } => {
            vec![*value, *signal]
        }
        Statement::TailCall(_, arguments) => arguments.clone(),
        Statement::Declare(_)
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Break(_)
        | Statement::Continue(_) => Vec::new(),
    }
}
