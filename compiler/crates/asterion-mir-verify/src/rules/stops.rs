//! Checks that the value of a stop is passed on once, on each way (ARC-19, EFF-13).
//!
//! `Stopped` gives the value that a stop carries in a local without counts. It is a result of a `handle`, a failure, or
//! the message of a panic, and has one reference that no count shows. Passed on twice, the object would be freed while
//! somebody has it. Passed on never, it would stay for ever. So it goes on exactly once: with `Unwind` or `Return` to
//! the caller, with `Set` to the result of the `handle`, or to a function of the runtime library that takes it.
//!
//! Where ways meet of which only some have such a value, the signal beside it says which, and this check does not follow
//! the signal: from there on, it says nothing about that local.
//!
//! It also says nothing where another stop goes on while a value waits. A call that cannot be stopped has no `Stopped`,
//! but its function can have some for others who call it. If the function is put in the place of the call, they stay, and
//! nobody lets go of the value there, because no program comes there.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::blocks;
use asterion_mir::ownership;
use asterion_mir::{Block, Class, Comparison, LabelId, LocalId, Statement, Value};

use crate::check::Reporter;
use crate::mistake::{Place, Rule, What};

/// What became of the value of a stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Has {
    /// The local has it.
    Value,
    /// It was passed on.
    Gone,
    /// Only some ways have it, or something has it that this check does not follow.
    Unknown,
}

/// What holds at a place. `None` where no way comes.
type Ways = Option<BTreeMap<LocalId, Has>>;

/// Checks a function.
pub(crate) fn check(reporter: &mut Reporter<'_>) {
    let code = reporter.code;
    let mut walk = Walk {
        reporter,
        now: Some(BTreeMap::new()),
        leaving: BTreeMap::new(),
        maybe: None,
        values: BTreeMap::new(),
        bare: BTreeSet::new(),
        empty: BTreeMap::new(),
        is_quiet: false,
        next: 0,
    };
    walk.block(&code.body);
}

struct Walk<'reporter, 'program> {
    reporter: &'reporter mut Reporter<'program>,
    now: Ways,
    /// What holds on the ways that leave each block or loop with a label.
    leaving: BTreeMap<LabelId, Ways>,
    /// The value that the last call takes only if it is stopped itself, as `ast_defer_leave` does.
    maybe: Option<LocalId>,
    /// The value beside each signal.
    values: BTreeMap<LocalId, LocalId>,
    /// The tokens of a stop that carries no object, as a `break` out of a `handle` does.
    bare: BTreeSet<LocalId>,
    /// The conditions that say that a stop has such a token, with the local for its value.
    empty: BTreeMap<LocalId, LocalId>,
    /// Whether the last value gives nothing beside its signal.
    is_quiet: bool,
    /// The number of the next statement.
    next: u32,
}

/// What holds where two ways meet.
fn meet(one: Ways, other: Ways) -> Ways {
    let (one, other) = match (one, other) {
        (None, ways) | (ways, None) => return ways,
        (Some(one), Some(other)) => (one, other),
    };
    let mut met = one.clone();
    for (local, has) in &other {
        if one.get(local) != Some(has) {
            met.insert(*local, Has::Unknown);
        }
    }
    for local in one.keys() {
        if !other.contains_key(local) {
            met.insert(*local, Has::Unknown);
        }
    }
    Some(met)
}

impl Walk<'_, '_> {
    fn block(&mut self, Block(statements): &Block) {
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            self.statement(statement, place);
        }
    }

    fn give(&mut self, local: LocalId, has: Has) {
        if let Some(now) = &mut self.now {
            now.insert(local, has);
        }
    }

    fn has(&self, local: LocalId) -> Option<Has> {
        self.now.as_ref()?.get(&local).copied()
    }

    /// A local passes on what it has.
    fn pass(&mut self, local: LocalId, place: Place) {
        match self.has(local) {
            Some(Has::Value) => self.give(local, Has::Gone),
            Some(Has::Gone) => {
                self.reporter.about(
                    Some(local),
                    Some(place),
                    What::Broken(Rule::StopPassedTwice),
                );
            }
            Some(Has::Unknown) | None => {}
        }
    }

    /// The function ends, or a local gets another value.
    fn lose(&mut self, only: Option<LocalId>, place: Place) {
        let now = self.now.clone().unwrap_or_default();
        for (local, has) in now {
            if has == Has::Value && only.is_none_or(|only| only == local) {
                self.reporter
                    .about(Some(local), Some(place), What::Broken(Rule::StopLost));
            }
        }
    }

    fn pass_all(&mut self, values: &[LocalId], place: Place) {
        for value in values {
            self.pass(*value, place);
        }
    }

    fn statement(&mut self, statement: &Statement, place: Place) {
        match statement {
            Statement::Let(local, value) => self.value(*local, value, place),
            Statement::Set(local, value) => self.set(*local, *value, place),
            Statement::Unwind { value, .. } => {
                self.pass(*value, place);
                self.now = None;
            }
            Statement::Further(values) => self.pass_all(values, place),
            Statement::Return(value) => {
                // A `return` inside of a `handle` is a stop, whose value is the result of the function.
                self.pass(*value, place);
                self.lose(None, place);
                self.now = None;
            }
            Statement::If {
                condition,
                then,
                otherwise,
            } => {
                let empty = self.empty.get(condition).copied();
                self.branches(&[then, otherwise], empty);
            }
            Statement::Switch { cases, .. } => {
                self.branches(&cases.iter().collect::<Vec<_>>(), None);
            }
            statement @ Statement::Stopped { .. } => self.stopped(statement, place),
            Statement::Loop(label, body) => {
                self.block(body);
                self.now = self.leaving.remove(label).flatten();
            }
            Statement::Labeled(label, body) => {
                self.block(body);
                let left = self.leaving.remove(label).flatten();
                self.now = meet(self.now.take(), left);
            }
            Statement::Break(label) => {
                let left = self.leaving.remove(label).flatten();
                self.leaving.insert(*label, meet(left, self.now.take()));
            }
            // A panic ends the program, or comes after the call that made it, which has left already.
            Statement::Continue(_) | Statement::Panic(..) => self.now = None,
            Statement::Declare(_)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    fn stopped(&mut self, statement: &Statement, place: Place) {
        let Statement::Stopped {
            value,
            signal,
            then,
        } = statement
        else {
            return;
        };
        self.values.insert(*signal, *value);
        let before = self.now.clone();
        if !self.is_quiet {
            self.give(*value, Has::Value);
        }
        if let Some(taken) = self.maybe.take() {
            self.pass(taken, place);
        }
        self.block(then);
        self.now = meet(before, self.now.take());
    }

    /// The ways through blocks of which one runs. In the first, the local `empty` has no object.
    fn branches(&mut self, blocks: &[&Block], mut empty: Option<LocalId>) {
        let before = self.now.take();
        let mut after = None;
        for block in blocks {
            self.now.clone_from(&before);
            if let Some(empty) = empty.take() {
                self.give(empty, Has::Unknown);
            }
            self.block(block);
            after = meet(after, self.now.take());
        }
        self.now = after;
    }

    fn set(&mut self, local: LocalId, value: LocalId, place: Place) {
        let has = self.has(value);
        self.pass(value, place);
        if self.reporter.class(local).is_some_and(Class::is_counted) {
            return;
        }
        self.lose(Some(local), place);
        match has {
            Some(Has::Gone) | None => {
                if let Some(now) = &mut self.now {
                    now.remove(&local);
                }
            }
            Some(has) => self.give(local, has),
        }
    }

    /// Notes a token of a stop without an object, and a comparison with one.
    fn token(&mut self, local: LocalId, value: &Value) {
        if let Value::Token(Class::Number) = value {
            self.bare.insert(local);
        }
        if let Value::Compare {
            operator: Comparison::Equal,
            left,
            right,
            ..
        } = value
            && let Some(stopped) = self.values.get(left)
            && self.bare.contains(right)
        {
            self.empty.insert(local, *stopped);
        }
    }

    fn value(&mut self, local: LocalId, value: &Value, place: Place) {
        self.is_quiet = ownership::stops_quietly(value);
        self.token(local, value);
        if let Value::Copy(from) = value {
            if let Some(has) = self.has(*from) {
                self.pass(*from, place);
                self.give(local, has);
            }
            return;
        }
        let takes =
            matches!(value, Value::Runtime(function, _) if ownership::takes_stop(*function));
        self.maybe = None;
        for read in blocks::locals_read(value) {
            if takes && ownership::gives_signal(value) {
                self.maybe = self.maybe.or(Some(read));
            } else if takes {
                self.pass(read, place);
            } else if self.has(read).is_some() {
                self.give(read, Has::Unknown);
            }
        }
    }
}
