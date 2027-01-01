//! Makes a closure or a handler once before a loop, if each round would make the same one.
//!
//! ```text
//! loop {                               token = token
//!   token = token                      clause = closure f {token}
//!   clause = closure f {token}         handler = new {clause}
//!   handler = new {clause}      =>     loop {
//!   call check(handler, row)             call check(handler, row)
//! }                                    }
//! ```
//!
//! Nothing changes a closure, a handler, or an object of handlers, and nobody can tell two of them with the same parts
//! apart. A cell in one is the same cell in each round, because it was made before the loop. What they hold is needed in
//! the next round in any case, so it is let go of no later. A token is a place on the stack of the function, the same one
//! in each round, and a stop signal with it never gets out of the round.
//!
//! A loop that ends before its first round makes them for nothing. So this takes only what each round comes by, and not
//! what is in a branch. It runs at the end, when no other pass can take one of them apart any more.

use std::collections::BTreeSet;
use std::mem;

use asterion_abi::HANDLERS;
use asterion_mir::{Block, Class, Function, Holds, Local, LocalId, Statement, Value};
use asterion_mir::{blocks, change};

use crate::fresh;
use crate::uses::Uses;

/// Changes a function.
pub(crate) fn before_loops(function: &mut Function) {
    let maker = Maker {
        uses: Uses::of(function),
        locals: &function.locals,
    };
    let body = mem::take(&mut function.body);
    function.body = maker.block(body);
}

struct Maker<'function> {
    uses: Uses,
    locals: &'function [Local],
}

impl Maker<'_> {
    fn block(&self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        for mut statement in statements {
            // The loops inside first, so that what they make once can leave this one as well.
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if let Statement::Loop(_, body) = &mut statement {
                output.extend(self.taken_out(body));
            }
            output.push(statement);
        }
        Block(output)
    }

    /// Takes out of the code of a loop what each round makes in the same way.
    fn taken_out(&self, body: &mut Block) -> Vec<Statement> {
        let mut round = Round {
            changing: fresh::defined_in(&body.0).locals.into_iter().collect(),
            simple: BTreeSet::new(),
            same: BTreeSet::new(),
        };
        round.changing.extend(fresh::set_in(body));
        self.find(body, &mut round);
        let mut taken = Vec::new();
        if !round.same.is_empty() {
            take(body, &round.same, &mut taken);
        }
        taken
    }

    /// Finds what each round makes in the same way, in the code that each of them comes by.
    fn find(&self, Block(statements): &Block, round: &mut Round) {
        for statement in statements {
            if let Statement::Labeled(_, inner) = statement {
                self.find(inner, round);
            }
            let Statement::Let(local, value) = statement else {
                continue;
            };
            let Some(declared) = self.local(*local).filter(|_| self.uses.is_fixed(*local)) else {
                continue;
            };
            let mut parts = blocks::locals_read(value);
            if let Class::Unknown { types, .. } = declared.class {
                parts.push(types);
            }
            if !parts.iter().all(|part| round.is_known(*part)) {
                continue;
            }
            if is_simple(value) {
                round.simple.insert(*local);
            } else if is_made_once(value, declared) {
                round.same.insert(*local);
                let simple = parts.into_iter().filter(|part| round.simple.contains(part));
                round.same.extend(simple.collect::<Vec<_>>());
            }
        }
    }

    fn local(&self, LocalId(local): LocalId) -> Option<&Local> {
        self.locals.get(usize::try_from(local).ok()?)
    }
}

/// What is known of the rounds of a loop.
struct Round {
    /// The locals that get a value in the loop.
    changing: BTreeSet<LocalId>,
    /// Those of them that get the same one each time, for nothing. They stay, unless something needs them before the loop.
    simple: BTreeSet<LocalId>,
    /// Those that are made before the loop.
    same: BTreeSet<LocalId>,
}

impl Round {
    fn is_known(&self, local: LocalId) -> bool {
        !self.changing.contains(&local)
            || self.simple.contains(&local)
            || self.same.contains(&local)
    }
}

/// Whether a value costs nothing and is the same each time.
fn is_simple(value: &Value) -> bool {
    matches!(
        value,
        Value::Token(_) | Value::Number(_) | Value::Absent | Value::Static(_)
    )
}

/// Whether a value is a closure, a handler, or an object of handlers.
fn is_made_once(value: &Value, local: &Local) -> bool {
    if let Value::New { tag, .. } = value {
        *tag == HANDLERS || matches!(local.holds, Holds::Handler(_))
    } else {
        matches!(value, Value::Closure(..))
    }
}

fn take(Block(statements): &mut Block, same: &BTreeSet<LocalId>, taken: &mut Vec<Statement>) {
    let mut left = Vec::new();
    for mut statement in mem::take(statements) {
        if matches!(&statement, Statement::Let(local, _) if same.contains(local)) {
            taken.push(statement);
            continue;
        }
        if let Statement::Labeled(_, inner) = &mut statement {
            take(inner, same, taken);
        }
        left.push(statement);
    }
    *statements = left;
}
