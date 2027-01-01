//! Handlers from further out, which go into the objects of handlers further in without a count.
//!
//! ```text
//! outer = runtime ast_callee_handlers(handlers, key)
//! inner = new 65535 {key, outer, parent, handlers}
//! call function(inner)
//! ```
//!
//! A function that calls another one with one more handler makes an object of handlers for it, and puts the handlers that
//! it got itself into that. The object counted them, and so did each one further in. A server has one object of handlers
//! for all of its requests, so all threads changed that count, up to ten times for each request.
//!
//! But a handler lives longer than all code that has it (decision 0117), and so do the handlers that a function gets: its
//! caller has them until the function ends. So they need no count in an object that does not live longer than the
//! function either. That is so if the object goes only to calls and into other such objects.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::{Block, Class, Function, Holds, LocalId, Statement, Value};
use asterion_mir::{blocks, ownership};

use crate::about;

/// Takes the counts from the handlers that a function gets from its caller, where they only go further in.
pub(crate) fn leave_out(function: &mut Function) {
    let locals = (0..).map(LocalId).zip(&function.locals);
    let numbers = locals.filter(|(_, local)| local.class == Class::Number);
    let numbers: BTreeSet<LocalId> = numbers.map(|(id, _)| id).collect();
    let given = function.parameters.iter().copied().enumerate();
    let given =
        given.filter(|(position, one)| !function.taken.has(*position) && numbers.contains(one));
    let mut rows = Rows {
        given: given.map(|(_, one)| one).collect(),
        ..Rows::default()
    };
    rows.scan(&function.body);
    if rows.found.is_empty() {
        return;
    }
    rows.spread_others();
    for (id, local) in (0..).map(LocalId).zip(&mut function.locals) {
        let is_value = local.class == Class::Object && local.holds == Holds::Value;
        if is_value && rows.found.contains(&id) && !rows.others.contains(&id) {
            local.class = Class::Number;
            local.holds = Holds::Kept;
        }
    }
}

/// What a function does with the handlers that it gets.
#[derive(Debug, Default)]
struct Rows {
    /// The parameters without counts, which stand for what the caller keeps.
    given: BTreeSet<LocalId>,
    /// The locals with handlers that were looked up in one of these.
    found: BTreeSet<LocalId>,
    /// What went into each object of handlers, and what each copy is one of.
    parts: BTreeMap<LocalId, Vec<LocalId>>,
    /// The locals whose value goes where it could live on.
    others: BTreeSet<LocalId>,
}

impl Rows {
    fn scan(&mut self, Block(statements): &Block) {
        for statement in statements {
            self.note(statement);
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner);
            }
        }
    }

    fn note(&mut self, statement: &Statement) {
        let Statement::Let(local, value) = statement else {
            self.others.extend(about::taken_by(statement));
            if let Statement::TrySet {
                changed, result, ..
            }
            | Statement::TryPush {
                changed, result, ..
            } = statement
            {
                self.others.extend([*changed, *result]);
            }
            return;
        };
        if let Some(fields) = ownership::made_of_handlers(value) {
            self.parts.insert(*local, fields.to_vec());
            return;
        }
        self.others.extend(about::taken_by(statement));
        self.others.extend(ownership::changes_argument(value));
        if let Value::Copy(from) = value {
            self.parts.insert(*local, vec![*from]);
        }
        let is_row = ownership::is_lookup(value) && ownership::looked_up_key(value).is_none();
        let from = ownership::read_from(value).filter(|from| self.given.contains(from));
        if is_row && from.is_some() {
            self.found.insert(*local);
        }
    }

    /// What is in an object that could live on could do so as well.
    fn spread_others(&mut self) {
        let mut left: Vec<LocalId> = self.others.iter().copied().collect();
        while let Some(local) = left.pop() {
            for part in self.parts.get(&local).into_iter().flatten() {
                if self.others.insert(*part) {
                    left.push(*part);
                }
            }
        }
    }
}
