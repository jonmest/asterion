//! Checks that a place from which an array was taken is filled again before anybody can see it (ARC-19, EXP-07).
//!
//! Right before `state.items` changes, `ast_empty_place` takes the array out of `state` and leaves an empty one there.
//! The step ends when the variable gets its new value, or when nobody needs what is left of the old one. Until then,
//! no other code may run, nothing may stop, and nobody may read the place. Everything beside it can be read: a new record
//! gets its other fields from the old one. A record that is made only to take the array out of it is never filled: the
//! simplifier keeps the fields of a variable apart where it can, and nobody but the step sees such a record.
//!
//! A step can have branches in between, such as a `match` that gives another field its value. The same holds for each
//! statement in them, and none may leave a block that began before the place was emptied.
//!
//! Two things are not proven here. The step can check a position again, and only the pass of Core that planned it knows
//! that this check cannot fail (`asterion-core/src/in_place`). And no program comes to the panic after the last arm of a
//! `match`. Every other panic is a mistake.

use std::collections::{BTreeMap, BTreeSet};
use std::slice::Iter;

use asterion_mir::{Block, LabelId, LocalId, PlaceStep, Statement, Value};
use asterion_mir::{blocks, ends, ownership};

use crate::check::Reporter;
use crate::mistake::{Place, Rule, What};

/// Checks a function.
pub(crate) fn check(reporter: &mut Reporter<'_>) {
    let code = reporter.code;
    let mut walk = Walk {
        reporter,
        numbers: BTreeMap::new(),
        never_shown: BTreeSet::new(),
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
    /// The locals with the text of a panic that no program comes to.
    never_shown: BTreeSet<LocalId>,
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
                let number = if let Value::Number(number) = value {
                    Some(*number)
                } else if let Value::Copy(from) = value {
                    // In a program for a debugger, a position with a name is a copy of the number.
                    self.numbers.get(from).copied()
                } else {
                    None
                };
                if let Some(number) = number {
                    self.numbers.insert(*local, number);
                }
                if ends::is_never_shown(value, &self.reporter.program.statics) {
                    self.never_shown.insert(*local);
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
        let mut empty = Empty {
            object,
            way,
            known: BTreeMap::from([(object, 0)]),
            began: Vec::new(),
        };
        for statement in after {
            if fills(statement, object) {
                return true;
            }
            if !self.is_unseen_by(statement, &mut empty) {
                return false;
            }
        }
        false
    }

    /// Whether a statement runs no other code, stops nowhere, and does not see the empty place.
    fn is_unseen_by(&self, statement: &Statement, empty: &mut Empty<'_>) -> bool {
        match statement {
            Statement::Let(local, value) => {
                if !is_harmless(value) {
                    return false;
                }
                match self.read(&empty.known, empty.way, value) {
                    Read::Beside => true,
                    Read::OnWay(steps) => {
                        empty.known.insert(*local, steps);
                        true
                    }
                    Read::Place => false,
                }
            }
            // In a branch, the variable could get its value on one way and not on another one.
            Statement::Set(local, value) => {
                *local != empty.object && !empty.known.contains_key(value)
            }
            // The cell of another variable gets a value. That runs no code.
            Statement::SetField { object, value, .. } => {
                !empty.known.contains_key(object) && !empty.known.contains_key(value)
            }
            Statement::TrySet { .. } | Statement::TryPush { .. } => {
                self.unseen_try(statement, empty)
            }
            // One way can let go of the variable, and does not need it any more then.
            Statement::Declare(_) | Statement::Dup(_) | Statement::Drop(_) => true,
            Statement::If { .. } | Statement::Switch { .. } => {
                self.only_checks(statement) || self.are_unseen_in(statement, empty)
            }
            Statement::Labeled(label, _) => {
                empty.began.push(*label);
                let are_unseen = self.are_unseen_in(statement, empty);
                empty.began.pop();
                are_unseen
            }
            Statement::Break(label) => empty.began.contains(label),
            Statement::Panic(message, _) => self.never_shown.contains(message),
            Statement::SetGlobal(..)
            | Statement::Loop(..)
            | Statement::Stopped { .. }
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Further(_)
            | Statement::Unwind { .. } => false,
        }
    }

    /// Whether a `TrySet` or `TryPush` does not see an empty place: it may replace the element on the
    /// way, and otherwise none of the locals that it reads is on the way.
    fn unseen_try(&self, statement: &Statement, empty: &mut Empty<'_>) -> bool {
        if let Statement::TrySet {
            changed,
            result,
            array,
            position,
            first,
            second,
        } = statement
        {
            if empty.known.contains_key(changed) || empty.known.contains_key(result) {
                return false;
            }
            if self.replaces(statement, empty) {
                return true;
            }
            return [*array, *position, *first]
                .into_iter()
                .chain(*second)
                .all(|local| !empty.known.contains_key(&local));
        }
        if let Statement::TryPush {
            changed,
            result,
            array,
            first,
            second,
            objects,
        } = statement
        {
            if empty.known.contains_key(changed) || empty.known.contains_key(result) {
                return false;
            }
            return [*array, *first]
                .into_iter()
                .chain(*second)
                .chain(*objects)
                .all(|local| !empty.known.contains_key(&local));
        }
        false
    }

    fn are_unseen_in(&self, statement: &Statement, empty: &mut Empty<'_>) -> bool {
        let inner = blocks::inner_blocks(statement).into_iter();
        let mut inner = inner.flat_map(|Block(inner)| inner);
        inner.all(|statement| self.is_unseen_by(statement, empty))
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

    /// Whether a `TrySet` replaces the element on the way to a place that was emptied.
    fn replaces(&self, statement: &Statement, empty: &Empty<'_>) -> bool {
        let Statement::TrySet {
            array,
            position,
            first,
            second,
            ..
        } = statement
        else {
            return false;
        };
        let Some(steps) = empty.known.get(array) else {
            return false;
        };
        empty.way.steps.get(*steps) == Some(&PlaceStep::Element)
            && self.is_same(*position, empty.way.position)
            && !empty.known.contains_key(first)
            && second.is_none_or(|second| !empty.known.contains_key(&second))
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

/// Whether a variable gets a new value, or nobody needs its old one any more.
fn fills(statement: &Statement, object: LocalId) -> bool {
    matches!(
        statement,
        Statement::Set(filled, _) | Statement::Drop(filled) | Statement::SetField { object: filled, .. }
            if *filled == object
    )
}

/// A place without its array.
struct Empty<'way> {
    object: LocalId,
    way: &'way Way,
    /// The locals with something on the way, and how many steps of it are behind each.
    known: BTreeMap<LocalId, usize>,
    /// The blocks around the statement that began after the place was emptied.
    began: Vec<LabelId>,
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
