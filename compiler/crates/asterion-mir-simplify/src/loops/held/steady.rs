//! Takes out variables that never change: each round gives them the value that they have.
//!
//! ```text
//! set types = l3                    loop {
//! loop {                              read l3
//!   read types                =>    }
//!   set types = copy types
//! }
//! ```
//!
//! After a function in a variable came apart, most of what it captured is like this.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;

use asterion_mir::{
    Block, Class, Function, LocalId, Statement, Static, StaticId, TypeBit, Value, blocks, change,
};

use crate::loops::held::sources::{Source, Sources};
use crate::uses::Uses;

/// Changes a function, and says whether it did.
pub(crate) fn replace(function: &mut Function, statics: &[Static], blank: StaticId) -> bool {
    let steady = Finder {
        uses: Uses::of(function),
        sources: Sources::of(function, statics, blank),
        function,
    }
    .find();
    if steady.is_empty() {
        return false;
    }
    let body = mem::take(&mut function.body);
    function.body = replaced(body, &steady);
    for local in &mut function.locals {
        if let Class::Unknown { types, .. } = &mut local.class
            && let Some(first) = steady.get(types)
        {
            *types = *first;
        }
    }
    true
}

struct Finder<'function> {
    uses: Uses,
    sources: Sources<'function>,
    function: &'function Function,
}

impl Finder<'_> {
    /// The variables that never change, each with the local that has the value.
    fn find(&self) -> BTreeMap<LocalId, LocalId> {
        let mut found = BTreeMap::new();
        self.look_through(&self.function.body, &BTreeSet::new(), &mut found);
        found
    }

    /// `seen` are the locals that have a value wherever this block is.
    fn look_through(
        &self,
        Block(statements): &Block,
        seen: &BTreeSet<LocalId>,
        found: &mut BTreeMap<LocalId, LocalId>,
    ) {
        let mut seen = seen.clone();
        seen.extend(&self.function.parameters);
        for statement in statements {
            // A variable begins with `Declare`, or with the copy of its first value.
            if let Statement::Declare(variable) | Statement::Let(variable, Value::Copy(_)) =
                statement
                && self.uses.of_local(*variable).sets > 0
                && let Some(first) = self.first_value(*variable, &seen)
            {
                found.insert(*variable, first);
            }
            if let Statement::Let(local, _) = statement {
                seen.insert(*local);
            }
            for inner in blocks::inner_blocks(statement) {
                self.look_through(inner, &seen, found);
            }
        }
    }

    /// The local whose value a variable always has, if that is there before the variable is.
    fn first_value(&self, variable: LocalId, seen: &BTreeSet<LocalId>) -> Option<LocalId> {
        let roots: Vec<_> = self
            .sources
            .roots(variable)
            .into_iter()
            .filter(|(_, source)| !self.sources.is_blank(*source))
            .collect();
        if roots.is_empty() {
            return None;
        }
        let is_first = |local: &LocalId| seen.contains(local) && self.uses.is_fixed(*local);
        let first = roots.iter().map(|(local, _)| *local).find(is_first)?;
        let is_same = |(local, source): &(LocalId, Source<'_>)| {
            *local == first || self.is_same(*source, first, variable)
        };
        let classes = [first, variable].map(|local| self.class(local));
        let [Some(of_first), Some(of_variable)] = classes else {
            return None;
        };
        (of_first == of_variable && roots.iter().all(is_same)).then_some(first)
    }

    /// Whether a value is that of `first`, if the variable has had this value so far.
    fn is_same(&self, source: Source<'_>, first: LocalId, variable: LocalId) -> bool {
        let known = self.sources.roots(first);
        let [(_, Source::Value(known))] = known.as_slice() else {
            return false;
        };
        let Source::Value(value) = source else {
            return false;
        };
        match (value, known) {
            (Value::Number(one), Value::Number(other)) => one == other,
            (Value::Static(one), Value::Static(other)) => one == other,
            (Value::Types(one), Value::Types(other)) => {
                let bits = one.iter().map(|bit| self.bit(*bit, other, variable));
                bits.eq(other.iter().map(|bit| Some(*bit)))
            }
            _ => false,
        }
    }

    /// A bit of a word about types, if the variable has the word `known`.
    fn bit(&self, bit: TypeBit, known: &[TypeBit], variable: LocalId) -> Option<TypeBit> {
        let TypeBit::From { types, bit: at } = bit else {
            return Some(bit);
        };
        let at_that = usize::try_from(at).ok()?;
        // The word is a copy of the variable: then it is the known one.
        let from = self.sources.roots(types);
        let of_variable = self.sources.roots(variable);
        let all = |local: &LocalId| of_variable.iter().any(|(root, _)| root == local);
        if types == variable || from.iter().all(|(root, _)| all(root)) {
            known.get(at_that).copied()
        } else {
            Some(bit)
        }
    }

    fn class(&self, LocalId(local): LocalId) -> Option<Class> {
        let local = self.function.locals.get(usize::try_from(local).ok()?)?;
        Some(local.class)
    }
}

/// The code without these variables.
fn replaced(Block(statements): Block, steady: &BTreeMap<LocalId, LocalId>) -> Block {
    let mut output = Vec::new();
    for mut statement in statements {
        if let Statement::Declare(local)
        | Statement::Set(local, _)
        | Statement::Let(local, Value::Copy(_)) = &statement
            && steady.contains_key(local)
        {
            continue;
        }
        for local in change::locals_used(&mut statement) {
            if let Some(first) = steady.get(local) {
                *local = *first;
            }
        }
        for inner in change::inner_blocks(&mut statement) {
            *inner = replaced(mem::take(inner), steady);
        }
        output.push(statement);
    }
    Block(output)
}
