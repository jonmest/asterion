//! Puts zero in the place of what nobody reads.

use std::collections::BTreeSet;
use std::mem;

use asterion_mir::{
    Block, Class, Function, FunctionId, Holds, Local, LocalId, MemberId, Statement, Value, blocks,
    change,
};

use crate::unread::read::{self, Read};

/// Changes a function, and says whether something in it can be left out now.
pub(crate) fn forget(id: FunctionId, function: &mut Function, read: &Read) -> bool {
    let mut unread = function.parameters.clone();
    unread.retain(|parameter| !read.reads_local(id, *parameter));
    // What only goes into a value that nobody reads is still there, as a field of a parameter that is zero now.
    let mut is_named = false;
    let mut zeros = BTreeSet::new();
    let mut left = vec![&function.body];
    while let Some(Block(statements)) = left.pop() {
        for statement in statements {
            if let Statement::Let(local, Value::Number(_)) = statement {
                zeros.insert(*local);
            }
            is_named = is_named
                || !unread.is_empty()
                    && blocks::locals_of(statement)
                        .iter()
                        .any(|local| unread.contains(local));
            left.extend(blocks::inner_blocks(statement));
        }
    }
    let body = mem::take(&mut function.body);
    let mut change = Change {
        id,
        read,
        function,
        zeros,
        has_changed: false,
    };
    let body = change.block(body);
    let has_changed = change.has_changed;
    function.body = body;
    for LocalId(parameter) in unread {
        // It is a number now, like the zero that calls pass. Who does not know the function still passes the value, and
        // keeps it.
        let position = usize::try_from(parameter).ok();
        if let Some(local) = position.and_then(|at| function.locals.get_mut(at))
            && local.holds == Holds::Value
        {
            local.class = Class::Number;
        }
    }
    has_changed || is_named
}

struct Change<'function> {
    id: FunctionId,
    read: &'function Read,
    function: &'function mut Function,
    /// The locals with a number that the code says. A zero in the place of one saves nothing.
    zeros: BTreeSet<LocalId>,
    has_changed: bool,
}

impl Change<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        for mut statement in statements {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if let Statement::Set(local, _) = &statement
                && !self.read.reads_local(self.id, *local)
            {
                self.has_changed = true;
                continue;
            }
            if let Statement::Let(_, value) = &mut statement {
                self.value(value, &mut output);
            }
            output.push(statement);
        }
        Block(output)
    }

    fn value(&mut self, value: &mut Value, output: &mut Vec<Statement>) {
        let read = self.read;
        if let Value::Call(called, arguments, _) = value {
            let called = *called;
            self.zeros(arguments, |at| read.reads_parameter(called, at), output);
        } else if let Value::Closure(code, captured) = value {
            let code = *code;
            let is_read = |at: usize| {
                let field = u32::try_from(at).ok().and_then(|at| at.checked_add(1));
                field.is_none_or(|field| read.reads_captured(code, field))
            };
            self.zeros(captured, is_read, output);
        } else if let Value::CallClosure(closure, arguments) = value
            && let Some(member) = self.member_of(*closure)
        {
            self.zeros(arguments, |at| read.reads_member(member, at + 1), output);
        }
    }

    fn member_of(&self, closure: LocalId) -> Option<MemberId> {
        read::member_of(self.function, closure)
    }

    fn zeros(
        &mut self,
        given: &mut [LocalId],
        is_read: impl Fn(usize) -> bool,
        output: &mut Vec<Statement>,
    ) {
        for (at, given) in given.iter_mut().enumerate() {
            if is_read(at)
                || self.zeros.contains(given)
                || !read::can_be_zero(self.function, *given)
            {
                continue;
            }
            let Ok(next) = u32::try_from(self.function.locals.len()) else {
                return;
            };
            self.function.locals.push(Local {
                name: "nothing".to_owned(),
                class: Class::Number,
                site: None,
                holds: Holds::Value,
            });
            let zero = LocalId(next);
            output.push(Statement::Let(zero, Value::Number(0)));
            self.zeros.insert(zero);
            *given = zero;
            self.has_changed = true;
        }
    }
}
