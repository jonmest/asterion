//! Checks that a place from which an array was taken is filled again before anybody can see it (ARC-19, EXP-07).
//!
//! Right before `state.items` changes, `ast_empty_place` takes the array out of `state` and leaves an empty one there.
//! The step ends when the variable gets its new value, or when nobody needs what is left of the old one. Until then,
//! no other code may run, nothing may stop, and nobody may read the place. Everything beside it can be read: a new record
//! gets its other fields from the old one. A record that is made only to take the array out of it is never filled: the
//! simplifier keeps the fields of a variable apart where it can, and nobody but the step sees such a record.
//!
//! One thing is not proven here. The step can check a position again, and only the pass of Core that planned it knows
//! that this check cannot fail (`asterion-core/src/in_place`).

use std::collections::{BTreeMap, BTreeSet};
use std::slice::Iter;

use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, LocalId, PlaceStep, Statement, Value};

use crate::check::Reporter;
use crate::mistake::{Place, Rule, What};

/// Checks a function.
pub(crate) fn check(reporter: &mut Reporter<'_>) {
    let code = reporter.code;
    let mut walk = Walk {
        reporter,
        numbers: BTreeMap::new(),
        made: BTreeSet::new(),
        named: BTreeSet::new(),
        next: 0,
    };
    walk.look_ahead(&code.body);
    walk.block(&code.body);
}

struct Walk<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    /// The locals that are a number. Each gets it only once.
    numbers: BTreeMap<LocalId, u64>,
    /// The locals that hold a new object with fields.
    made: BTreeSet<LocalId>,
    /// The locals that a statement names which does something else than taking an array out of them.
    named: BTreeSet<LocalId>,
    /// The number of the next statement.
    next: u32,
}

impl Walk<'_, '_> {
    /// Finds the locals that are a number, and those that are named elsewhere.
    fn look_ahead(&mut self, Block(statements): &Block) {
        for statement in statements {
            if let Statement::Let(local, value) = statement {
                if let Value::Number(number) = value {
                    self.numbers.insert(*local, *number);
                }
                if let Value::New { .. } = value {
                    self.made.insert(*local);
                }
                if ownership::emptied_place(value).is_none() {
                    self.named.extend(blocks::locals_read(value));
                }
            } else if !matches!(statement, Statement::Drop(_)) {
                self.named.extend(blocks::locals_of(statement));
            }
            for inner in blocks::inner_blocks(statement) {
                self.look_ahead(inner);
            }
        }
    }

    /// Whether only the steps that take an array out of it name a new object.
    fn is_unseen(&self, object: LocalId) -> bool {
        self.made.contains(&object) && !self.named.contains(&object)
    }

    fn block(&mut self, Block(statements): &Block) {
        let mut left = statements.iter();
        while let Some(statement) = left.next() {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            if let Statement::Let(_, value) = statement
                && let Some([object, path, position]) = ownership::emptied_place(value)
            {
                let path = self.numbers.get(&path).copied();
                let steps = path.map(ownership::way).unwrap_or_default();
                let way = Way { steps, position };
                if !self.is_unseen(object) && !self.is_filled(object, &way, left.clone()) {
                    let what = What::Broken(Rule::EmptyPlaceSeen);
                    self.reporter.about(Some(object), Some(place), what);
                }
            }
            for inner in blocks::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }

    /// Whether the statements after it fill the place in `object` before anybody can see that it is empty.
    fn is_filled(&self, object: LocalId, way: &Way, after: Iter<'_, Statement>) -> bool {
        // The locals with something on the way, and how many steps of it are behind each.
        let mut known = BTreeMap::from([(object, 0)]);
        for statement in after {
            if self.is_calm_branch(statement, &known) {
                continue;
            }
            match statement {
                Statement::Set(local, _) | Statement::Drop(local) if *local == object => {
                    return true;
                }
                Statement::SetField { object: cell, .. } if *cell == object => return true,
                Statement::Let(local, value) if is_harmless(value) => {
                    match self.read(&known, way, value) {
                        Read::Beside => {}
                        Read::OnWay(steps) => {
                            known.insert(*local, steps);
                        }
                        Read::Place => return false,
                    }
                }
                Statement::If { .. } if self.only_checks(statement) => {}
                Statement::Set(_, value) if !known.contains_key(value) => {}
                // The cell of another variable gets a value. That runs no code.
                Statement::SetField { object, value, .. }
                    if !known.contains_key(object) && !known.contains_key(value) => {}
                Statement::Declare(_) | Statement::Dup(_) | Statement::Drop(_) => {}
                Statement::Let(..)
                | Statement::Set(..)
                | Statement::SetGlobal(..)
                | Statement::SetField { .. }
                | Statement::If { .. }
                | Statement::Switch { .. }
                | Statement::Loop(..)
                | Statement::Labeled(..)
                | Statement::Stopped { .. }
                | Statement::Break(_)
                | Statement::Continue(_)
                | Statement::Return(_)
                | Statement::Unwind { .. }
                | Statement::Panic(..) => return false,
            }
        }
        false
    }

    /// Whether a branch runs no other code, stops nowhere, leaves nothing, and has nothing to do with these locals.
    fn is_calm_branch(&self, statement: &Statement, known: &BTreeMap<LocalId, usize>) -> bool {
        let is_branch = matches!(
            statement,
            Statement::If { .. } | Statement::Switch { .. } | Statement::Labeled(..)
        );
        let mut inner = blocks::inner_blocks(statement).into_iter();
        is_branch
            && inner.all(|Block(inner)| {
                inner.iter().all(|statement| {
                    let names = blocks::locals_of(statement);
                    let is_apart = !names.iter().any(|local| known.contains_key(local));
                    let is_calm = match statement {
                        Statement::Let(_, value) => is_harmless(value),
                        Statement::Set(..)
                        | Statement::Declare(_)
                        | Statement::Dup(_)
                        | Statement::Drop(_) => true,
                        Statement::If { .. }
                        | Statement::Switch { .. }
                        | Statement::Labeled(..)
                        | Statement::SetGlobal(..)
                        | Statement::SetField { .. }
                        | Statement::Loop(..)
                        | Statement::Break(_)
                        | Statement::Continue(_)
                        | Statement::Return(_)
                        | Statement::Stopped { .. }
                        | Statement::Unwind { .. }
                        | Statement::Panic(..) => self.is_calm_branch(statement, known),
                    };
                    is_apart && is_calm
                })
            })
    }

    /// Whether an `if` only panics in one branch, and changes nothing but counts in the other.
    fn only_checks(&self, statement: &Statement) -> bool {
        let inner = blocks::inner_blocks(statement);
        inner.into_iter().all(|Block(inner)| {
            let panics = |statement: &Statement| {
                matches!(statement, Statement::Let(_, value) if self.reporter.ends.never_returns(value))
            };
            let counts = |statement: &Statement| {
                matches!(statement, Statement::Dup(_) | Statement::Drop(_))
            };
            inner.iter().any(panics) || inner.iter().all(counts)
        })
    }

    /// Whether two locals are the same position.
    fn is_same(&self, one: LocalId, other: LocalId) -> bool {
        let number = self.numbers.get(&one);
        one == other || number.is_some() && number == self.numbers.get(&other)
    }

    fn read(&self, known: &BTreeMap<LocalId, usize>, way: &Way, value: &Value) -> Read {
        if let Some([array, position, item]) = ownership::replaced_element(value)
            && let Some(steps) = known.get(&array)
            && way.steps.get(*steps) == Some(&PlaceStep::Element)
            && self.is_same(position, way.position)
            && !known.contains_key(&item)
        {
            // The element with the place goes, so what this gives has no empty place. The variable still has one.
            return Read::Beside;
        }
        read(known, &way.steps, value)
    }
}

/// The way from an object to the place that was emptied.
struct Way {
    steps: Vec<PlaceStep>,
    /// The position of the element on the way, if there is one.
    position: LocalId,
}

/// What a value reads of the object with an empty place.
enum Read {
    /// Nothing, or something beside the way to the place.
    Beside,
    /// What is behind this many steps of the way.
    OnWay(usize),
    /// The place itself, or all of the object.
    Place,
}

fn read(known: &BTreeMap<LocalId, usize>, way: &[PlaceStep], value: &Value) -> Read {
    if ownership::emptied_place(value).is_some() {
        // The same step can change more than one array.
        return Read::Beside;
    }
    if let Value::Copy(from) = value
        && let Some(steps) = known.get(from)
    {
        return Read::OnWay(*steps);
    }
    let (from, field) = if let Value::Field(from, field) = value {
        (from, Some(*field))
    } else if let Value::Element(from, _) = value {
        (from, None)
    } else {
        let mut read = blocks::locals_read(value).into_iter();
        let is_length = matches!(value, Value::Length(_));
        let is_known = !is_length && read.any(|local| known.contains_key(&local));
        return if is_known { Read::Place } else { Read::Beside };
    };
    let Some(steps) = known.get(from).copied() else {
        return Read::Beside;
    };
    let is_on_way = match way.get(steps) {
        Some(PlaceStep::Field(next)) => field == Some(*next),
        Some(PlaceStep::Cell | PlaceStep::Element) => true,
        None => return Read::Place,
    };
    if !is_on_way {
        Read::Beside
    } else if steps + 1 == way.len() {
        Read::Place
    } else {
        Read::OnWay(steps + 1)
    }
}

/// Whether no other code runs while a value is computed, and nothing can stop there. A function of the runtime library
/// that cannot be stopped neither waits nor runs a function of the program, because it could not pass on a stop of that.
fn is_harmless(value: &Value) -> bool {
    !ownership::gives_signal(value)
}
