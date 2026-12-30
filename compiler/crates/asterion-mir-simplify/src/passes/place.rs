//! Lets a local begin where it gets its value.
//!
//! A local that is declared before some branches and used in only one of them is declared in that one. A local that is
//! declared and gets its one value later in the same block gets it there with `Let`, so that the other passes know it.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::{Block, Class, Function, LocalId, Statement, Value};
use asterion_mir::{blocks, change};

use crate::uses::Uses;

/// Changes a function, and says whether it did.
pub(crate) fn place(function: &mut Function) -> bool {
    let mut body = mem::take(&mut function.body);
    let has_sunk = sink(&mut body);
    function.body = body;
    has_sunk | give_values(function)
}

/// Moves each `Declare` into the one block that uses the local. Gives back whether there was one.
fn sink(Block(statements): &mut Block) -> bool {
    let places = places_of(statements);
    let mut sunk: BTreeMap<Place, Vec<Statement>> = BTreeMap::new();
    for (local, place) in &places {
        if *place != Place::Here {
            let there = sunk.entry(*place).or_default();
            there.push(Statement::Declare(*local));
        }
    }
    let mut has_changed = !sunk.is_empty();
    for (at, statement) in statements.iter_mut().enumerate() {
        for (block, Block(inner)) in change::inner_blocks(statement).into_iter().enumerate() {
            if let Some(declared) = sunk.remove(&Place::Inside { at, block }) {
                inner.splice(0..0, declared);
            }
        }
    }
    if has_changed {
        statements.retain(|statement| {
            !matches!(statement, Statement::Declare(local)
                if matches!(places.get(local), Some(Place::Inside { .. })))
        });
    }
    for statement in statements {
        for inner in change::inner_blocks(statement) {
            has_changed |= sink(inner);
        }
    }
    has_changed
}

/// Where a block uses the locals that it declares.
fn places_of(statements: &[Statement]) -> BTreeMap<LocalId, Place> {
    let declared = statements.iter().filter_map(declared_by);
    let mut places = Places {
        declared: declared.collect(),
        found: BTreeMap::new(),
    };
    if places.declared.is_empty() {
        return places.found;
    }
    for (at, statement) in statements.iter().enumerate() {
        if declared_by(statement).is_none() {
            for local in blocks::locals_of(statement) {
                places.note(local, Place::Here);
            }
        }
        // A round of a loop can read what an earlier one gave the local.
        let is_loop = matches!(statement, Statement::Loop(..));
        for (block, inner) in blocks::inner_blocks(statement).into_iter().enumerate() {
            let inside = Place::Inside { at, block };
            let place = if is_loop { Place::Here } else { inside };
            for local in named_in(inner) {
                places.note(local, place);
            }
        }
    }
    places.found
}

fn declared_by(statement: &Statement) -> Option<LocalId> {
    if let Statement::Declare(local) = statement {
        Some(*local)
    } else {
        None
    }
}

struct Places {
    declared: BTreeSet<LocalId>,
    found: BTreeMap<LocalId, Place>,
}

impl Places {
    fn note(&mut self, local: LocalId, place: Place) {
        if self.declared.contains(&local)
            && self
                .found
                .insert(local, place)
                .is_some_and(|before| before != place)
        {
            self.found.insert(local, Place::Here);
        }
    }
}

/// Where a block uses a local.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    /// In more than one place, or directly in the block.
    Here,
    /// Only in one block inside of the statement at a position.
    Inside { at: usize, block: usize },
}

fn named_in(Block(statements): &Block) -> BTreeSet<LocalId> {
    let mut found = BTreeSet::new();
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        found.extend(blocks::locals_of(statement));
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    found
}

/// Gives each local that is declared first, and gets its one value later in the same block, its value there.
fn give_values(function: &mut Function) -> bool {
    let body = mem::take(&mut function.body);
    function.body = body.clone();
    let mut giver = Giver {
        uses: Uses::of(function),
        function,
        same: BTreeMap::new(),
        has_changed: false,
    };
    let mut body = giver.block(body);
    let Giver {
        same, has_changed, ..
    } = giver;
    if !same.is_empty() {
        rename(&mut body, &same);
    }
    function.body = body;
    has_changed
}

struct Giver<'function> {
    uses: Uses,
    function: &'function Function,
    /// The objects that stand for locals without counts that only pass them on.
    same: BTreeMap<LocalId, LocalId>,
    has_changed: bool,
}

/// How the one `Set` of a local becomes its definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// The local is a copy.
    Copy,
    /// The value stands for the local everywhere.
    Same,
}

impl Giver<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output: Vec<Option<Statement>> = Vec::new();
        // Where the locals are declared that this block may give their value.
        let mut declared = BTreeMap::new();
        for mut statement in statements {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if let Statement::Declare(local) = statement {
                let used = self.uses.of_local(local);
                if used.sets == 1 && used.declares == 1 && used.lets == 0 {
                    declared.insert(local, output.len());
                }
            }
            if let Statement::Set(local, value) = statement
                && let Some(way) = self.way(local, value)
                && let Some(at) = declared.remove(&local)
            {
                self.has_changed = true;
                if let Some(place) = output.get_mut(at) {
                    *place = None;
                }
                match way {
                    Way::Copy => output.push(Some(Statement::Let(local, Value::Copy(value)))),
                    Way::Same => {
                        self.same.insert(local, value);
                    }
                }
                continue;
            }
            output.push(Some(statement));
        }
        Block(output.into_iter().flatten().collect())
    }

    fn way(&self, local: LocalId, value: LocalId) -> Option<Way> {
        let (own, other) = (self.class(local)?, self.class(value)?);
        if own == other {
            return Some(Way::Copy);
        }
        // The value of a stop is in a local without counts, which passes its one reference on. An object that is
        // passed on in its place gets another reference for it, as at any other place that takes it over.
        let used = self.uses.of_local(local);
        let is_passed = used.reads == used.passed && self.uses.is_fixed(value);
        (own == Class::Number && other.is_counted() && is_passed).then_some(Way::Same)
    }

    fn class(&self, LocalId(local): LocalId) -> Option<Class> {
        let local = self.function.locals.get(usize::try_from(local).ok()?)?;
        Some(local.class)
    }
}

fn rename(Block(statements): &mut Block, same: &BTreeMap<LocalId, LocalId>) {
    for statement in statements {
        for local in change::locals_used(statement) {
            while let Some(found) = same.get(local) {
                *local = *found;
            }
        }
        for inner in change::inner_blocks(statement) {
            rename(inner, same);
        }
    }
}
