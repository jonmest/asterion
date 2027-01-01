//! Variables that only walk through what the caller keeps, which need no counts.
//!
//! ```text
//! fn length(list: local List[i64]) -> i64 {       rest = list
//!   if let [_, ..rest] = list {                   loop {
//!     1 + length(rest)                =>            next = field rest.1
//!   } else { 0 }                                    rest = next
//! }                                               }
//! ```
//!
//! A variable that gets several values owns each of them, because what it was read from can go before the next one
//! comes. So every step of a walk along a list counted up for the next part and down for the last one. But if the caller
//! keeps the list, it keeps everything in it until the function ends: no object changes, and what is in a cell is not
//! looked at here. Such variables, and what they get their values from, become locals without counts, marked with
//! `Holds::Kept`. The check of MIR proves for each of them that it is so.
//!
//! It is so only if each value comes from such a parameter or is a part of the program, and if nobody takes one of them
//! over: into an object, into a variable that owns its value, as a result, or to change it in place. Those need a
//! reference that they can hand on.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::{Block, Class, Function, Holds, LocalId, Statement, Value};
use asterion_mir::{blocks, ownership};

use crate::about;

/// Takes the counts from the variables of a function that need none. What it takes over has to be known.
pub(crate) fn leave_out(function: &mut Function) {
    let mut walks = Walks::default();
    walks.scan(&function.body);
    if walks.variables.is_empty() {
        return;
    }
    for (position, parameter) in function.parameters.iter().enumerate() {
        if function.taken.has(position) {
            walks.others.insert(*parameter);
        } else {
            walks.kept.insert(*parameter);
        }
    }
    for (id, local) in (0..).map(LocalId).zip(&function.locals) {
        if local.class != Class::Object || local.holds != Holds::Value {
            walks.others.insert(id);
        }
    }
    let found = walks.found();
    for (id, local) in (0..).map(LocalId).zip(&mut function.locals) {
        if found.contains(&id) {
            local.class = Class::Number;
            local.holds = Holds::Kept;
        }
    }
}

/// What a function does with its locals.
#[derive(Debug, Default)]
struct Walks {
    /// The parameters that the caller keeps.
    kept: BTreeSet<LocalId>,
    /// The locals that each one gets its values from.
    from: BTreeMap<LocalId, BTreeSet<LocalId>>,
    /// The variables that a `Set` gives the value of each local.
    into: BTreeMap<LocalId, BTreeSet<LocalId>>,
    /// The locals that a `Set` gives a value.
    variables: BTreeSet<LocalId>,
    /// Those that need counts, whatever they get.
    others: BTreeSet<LocalId>,
}

impl Walks {
    fn scan(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.note(statement);
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner);
            }
        }
    }

    fn note(&mut self, statement: &Statement) {
        if let Statement::Set(local, value) = statement {
            self.variables.insert(*local);
            self.from.entry(*local).or_default().insert(*value);
            self.into.entry(*value).or_default().insert(*local);
            return;
        }
        self.others.extend(about::taken_by(statement));
        if let Statement::Stopped { value, signal, .. } = statement {
            self.others.extend([*value, *signal]);
        }
        if let Statement::TrySet {
            changed, result, ..
        }
        | Statement::TryPush {
            changed, result, ..
        } = statement
        {
            self.others.extend([*changed, *result]);
        }
        if let Statement::Let(local, value) = statement {
            self.others.extend(ownership::changes_argument(value));
            // What is a part of the program is never freed.
            let is_static = matches!(value, Value::Static(_));
            let from = read_whole(value);
            if from.is_none() && !is_static {
                self.others.insert(*local);
            }
            self.from.entry(*local).or_default().extend(from);
        }
    }

    /// The variables that walk through a parameter, with all that they get their values from.
    fn found(mut self) -> BTreeSet<LocalId> {
        self.spread_others();
        let (mut found, mut without) = (BTreeSet::new(), BTreeSet::new());
        for variable in &self.variables {
            let is_known = found.contains(variable) || without.contains(variable);
            if is_known || !self.is_walk(*variable) {
                continue;
            }
            let together = self.together(*variable);
            if together.is_disjoint(&self.kept) {
                without.extend(together);
            } else {
                found.extend(together);
            }
        }
        found
    }

    /// The local, all that gets its value, and all that it gets its values from. If one of them needs no counts, the
    /// others need none.
    fn together(&self, local: LocalId) -> BTreeSet<LocalId> {
        let mut found = BTreeSet::new();
        let mut left = vec![local];
        while let Some(local) = left.pop() {
            if found.insert(local) {
                let from = self.from.get(&local).into_iter().flatten();
                let into = self.into.get(&local).into_iter().flatten();
                left.extend(from.chain(into));
            }
        }
        found
    }

    fn is_walk(&self, local: LocalId) -> bool {
        !self.others.contains(&local)
    }

    /// What gets a value from a local that needs counts needs them as well, and so does what a variable that needs them
    /// gets its values from. A local that nobody gives a value is a parameter, or never read.
    fn spread_others(&mut self) {
        let mut left: Vec<LocalId> = self.others.iter().copied().collect();
        let given = self.from.keys().chain(self.kept.iter()).copied();
        let given: BTreeSet<LocalId> = given.collect();
        let without = self.from.values().flatten().copied();
        left.extend(without.filter(|local| !given.contains(local)));
        let mut readers: BTreeMap<LocalId, BTreeSet<LocalId>> = BTreeMap::new();
        for (local, from) in &self.from {
            for from in from {
                readers.entry(*from).or_default().insert(*local);
            }
        }
        while let Some(local) = left.pop() {
            self.others.insert(local);
            let mut next: Vec<LocalId> =
                readers.get(&local).into_iter().flatten().copied().collect();
            if self.variables.contains(&local) {
                next.extend(self.from.get(&local).into_iter().flatten());
            }
            left.extend(next.into_iter().filter(|next| !self.others.contains(next)));
        }
    }
}

/// The local that a value is read from, if it is that one itself or a part of it.
fn read_whole(value: &Value) -> Option<LocalId> {
    if let Value::Copy(from) | Value::Field(from, _) | Value::Element(from, _) = value {
        Some(*from)
    } else {
        None
    }
}
