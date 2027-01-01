//! Puts a joined loop into its block, and beside it the loops as they were, for when it would panic.

use std::collections::BTreeSet;
use std::slice;

use asterion_mir::{Block, Class, LocalId, Statement, Value, blocks};

use crate::fresh;
use crate::loops::counted::{self, START};
use crate::loops::join::given::Has;
use crate::loops::join::pass::Joiner;
use crate::loops::join::quiet;
use crate::loops::join::region::{self, Joined, Region};
use crate::loops::join::stage;

/// How many statements the loops can have that are there twice then.
const MOST_AGAIN: usize = 400;

/// The variables that a joined loop changes.
struct Changed {
    /// Those that begin with the loops.
    own: BTreeSet<LocalId>,
    /// Those that were there before.
    outer: BTreeSet<LocalId>,
}

impl Joiner<'_> {
    /// The block with the joined loop. `code` is the block as it was.
    pub(super) fn finished(&mut self, mut region: Region, code: &[Statement]) -> Option<Joined> {
        let left = region.work.len().checked_sub(region.end)?;
        let last = code.len().checked_sub(left)?;
        let after = region.work.split_off(region.end + 1);
        let merged = region.work.pop()?;
        if !region.runs_again {
            return Some(self.without_again(region, merged, after));
        }
        let (from, changed) = self.begins_again(&region, &merged)?;
        let mut prepared = region.work.split_off(from);
        let as_they_were = self.as_they_were(&region, code, last, from)?;
        if fresh::size(&as_they_were, MOST_AGAIN) > MOST_AGAIN {
            return None;
        }
        self.given.follow(&region.work);
        self.given.follow(&prepared);
        let kept = self.old_values(&changed)?;
        let first_new = self.into.locals.len();
        let defined: BTreeSet<LocalId> = fresh::defined_in(&as_they_were)
            .locals
            .into_iter()
            .collect();
        let (names, copied) = fresh::copy_with_names(&as_they_were, &mut self.into);
        self.rare_locals(first_new);
        let mut again = Vec::new();
        for local in kept {
            let kept = self.number("kept")?;
            prepared.push(Statement::Let(kept, Value::Copy(local)));
            again.push(Statement::Set(local, kept));
        }
        again.extend(copied);
        let restoring = Restoring {
            after: &after,
            setup: &region.setup,
            defined: &defined,
            changed: &changed,
            names: &names,
        };
        restore(&mut again, &restoring);
        let mut joined = region.asks;
        joined.extend(quiet::quiet(vec![merged], region.again, &mut self.into)?);
        let mut joined: Vec<Statement> = joined.into_iter().map(|one| self.inside(one)).collect();
        let done = self.into.label();
        joined.push(Statement::Break(done));
        let mut both = vec![Statement::Labeled(region.again, Block(joined))];
        both.extend(again);
        prepared.push(Statement::Labeled(done, Block(both)));
        prepared.extend(region.setup);
        Some(Joined {
            before: region.work,
            code: prepared,
            after,
        })
    }

    /// A region that does not run the loops again when the joined loop stops.
    fn without_again(
        &mut self,
        mut region: Region,
        merged: Statement,
        after: Vec<Statement>,
    ) -> Joined {
        self.given.follow(&region.work);
        let merged = self.inside(merged);
        let setup: Vec<Statement> = region
            .setup
            .into_iter()
            .map(|statement| self.inside(statement))
            .collect();
        let start = region.work.split_off(region.start);
        let mut code: Vec<Statement> = start.into_iter().chain([merged]).collect();
        code.extend(setup);
        Joined {
            before: region.work,
            code,
            after,
        }
    }

    /// The old values of the variables that are outside of the loops.
    fn old_values(&self, changed: &Changed) -> Option<Vec<LocalId>> {
        let mut kept = Vec::new();
        for local in &changed.outer {
            // One that has no value yet needs none back.
            if self.given.of(*local)? == Has::Value {
                kept.push(*local);
            }
        }
        Some(kept)
    }

    /// Notes that the locals made for the code that runs again are only in rare code.
    fn rare_locals(&mut self, first_new: usize) {
        for local in first_new..self.into.locals.len() {
            self.chains
                .rare
                .extend(u32::try_from(local).ok().map(LocalId));
        }
    }

    /// Where in the work the loops begin that can run twice, and the variables that they change. All before that runs
    /// once. `None` if a variable cannot get its old value back.
    fn begins_again(&self, region: &Region, merged: &Statement) -> Option<(usize, Changed)> {
        let work = &region.work;
        let mut from = region.start;
        while !region::can_move(work.get(from..)?) {
            from += 1;
        }
        let merged = slice::from_ref(merged);
        let inside: BTreeSet<LocalId> = fresh::defined_in(merged).locals.into_iter().collect();
        let set = fresh::set_in(&Block(merged.to_vec())).into_iter();
        let set: BTreeSet<LocalId> = set.filter(|local| !inside.contains(local)).collect();
        // An array that grows in the loops would be copied to have it back, so its start has to run again as well.
        for local in &set {
            if self.class(*local) != Some(Class::Number) {
                let begins = work.iter().position(|statement| gives(statement, *local))?;
                if begins < from && !region::can_move(work.get(begins..)?) {
                    return None;
                }
                from = from.min(begins);
            }
        }
        let own: BTreeSet<LocalId> = set
            .iter()
            .copied()
            .filter(|local| {
                work.iter()
                    .skip(from)
                    .any(|statement| gives(statement, *local))
            })
            .collect();
        let outer = set.difference(&own).copied().collect();
        Some((from, Changed { own, outer }))
    }

    /// The loops as they were, from the position `from` of the work on, with the starts of the arrays that went away.
    fn as_they_were(
        &self,
        region: &Region,
        code: &[Statement],
        last: usize,
        from: usize,
    ) -> Option<Vec<Statement>> {
        if from <= region.start {
            return Some(code.get(from..=last)?.to_vec());
        }
        // What runs only once stands between the start of an array and its loop.
        let mut skipped = from - region.start;
        let mut found = Vec::new();
        let mut at = region.start;
        while at <= last {
            let start = counted::empty_array(code, at, self.fixed.statics);
            if start.is_some_and(|array| region.arrays.contains(&array)) {
                found.extend_from_slice(code.get(at..at + START)?);
                at += START;
            } else {
                if skipped == 0 {
                    found.push(code.get(at)?.clone());
                }
                skipped = skipped.saturating_sub(1);
                at += 1;
            }
        }
        Some(found)
    }
}

/// What the code after the loops and the code that runs again need.
struct Restoring<'code> {
    after: &'code [Statement],
    setup: &'code [Statement],
    defined: &'code BTreeSet<LocalId>,
    changed: &'code Changed,
    names: &'code fresh::Names,
}

/// Gives the variables that the code after the loops reads the values of the loops that ran again.
fn restore(again: &mut Vec<Statement>, state: &Restoring<'_>) {
    let mut needed = mentioned(state.after);
    needed.extend(mentioned(state.setup));
    let mut restored = BTreeSet::new();
    for local in state.defined {
        if needed.contains(local) && restored.insert(*local) {
            again.push(Statement::Set(*local, state.names.local(*local)));
        }
    }
    for local in &state.changed.own {
        if (needed.contains(local) || stage::mentions(state.after, *local) > 0)
            && restored.insert(*local)
        {
            again.push(Statement::Set(*local, state.names.local(*local)));
        }
    }
}

/// The locals that some statements mention, also inside of blocks.
fn mentioned(statements: &[Statement]) -> BTreeSet<LocalId> {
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

/// Whether a statement says that a local exists.
fn gives(statement: &Statement, local: LocalId) -> bool {
    matches!(statement, Statement::Let(given, _) | Statement::Declare(given) if *given == local)
}
