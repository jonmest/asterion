//! The code that can change a variable while a change or a read of it waits.
//!
//! A change reads the old array from the variable first, and changes it in place only after its
//! other arguments. If anything changed the variable in place in between, the old array would get
//! that change too, and the new value would have both. The same holds for a read that gives the
//! array to a function that reads elements while other code runs. Clauses of handlers and closures
//! can change a variable from outside, so a call or an operation in between can do it.

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::library::Library;
use crate::in_place::tree::{self, Link, Reach, Tree};
use crate::tree::{Body, Effects, Expr, ExprId, VariableId};

/// The code that changes a variable, ordered from the one that can run in the fewest places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Changers {
    /// Only the code of its own block, one step after another.
    Block,
    /// Also clauses of handlers, which only an operation can run, from the code that it handles.
    Clauses,
    /// Also closures or deferred code, which a call of anything can run.
    Closures,
}

/// How code is reached from the block that declares a variable, if it is inside of it.
pub(super) fn reached(
    tree: &Tree,
    body: &Body,
    mut expr: ExprId,
    block: ExprId,
) -> Option<Changers> {
    let mut changers = Changers::Block;
    while expr != block {
        if tree.is_repeated(expr) {
            return None;
        }
        let Link {
            expr: parent,
            reach,
        } = tree.link(expr)?;
        if reach == Reach::Later {
            let is_clause = matches!(body.expressions[parent], Expr::Handle { .. });
            let later = if is_clause {
                Changers::Clauses
            } else {
                Changers::Closures
            };
            changers = changers.max(later);
        }
        expr = parent;
    }
    Some(changers)
}

/// A variable that may be changed in place, and the code that can change it.
pub(super) struct Region<'code> {
    pub(super) body: &'code Body,
    pub(super) library: &'code Library,
    pub(super) variable: VariableId,
    pub(super) changers: Changers,
}

impl Region<'_> {
    /// Whether running code can change the variable, other than with `except`.
    pub(super) fn may_change(&self, code: ExprId, except: Option<ExprId>) -> bool {
        let mut left = vec![code];
        while let Some(expr) = left.pop() {
            if Some(expr) != except && self.changes(expr) {
                return true;
            }
            for link in tree::children(&self.body.expressions[expr]) {
                if link.reach == Reach::Here {
                    left.push(link.expr);
                }
            }
        }
        false
    }

    /// Whether an expression itself, without what is inside of it, can change the variable.
    fn changes(&self, expr: ExprId) -> bool {
        let is_outside = self.changers != Changers::Block;
        match &self.body.expressions[expr] {
            Expr::Assign { variable, .. } => *variable == self.variable,
            Expr::Perform { .. } | Expr::Resume(_) | Expr::Handle { .. } | Expr::Defer { .. } => {
                is_outside
            }
            Expr::Call { used, effects, .. } => match self.library.wrapped(used) {
                Some(function) => self.built_in_changes(function, effects),
                None => self.call_changes(effects),
            },
            Expr::Apply { effects, .. } => self.call_changes(effects),
            Expr::BuiltIn {
                function, effects, ..
            } => self.built_in_changes(*function, effects),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Block { .. }
            | Expr::Match { .. }
            | Expr::Function(_)
            | Expr::Value(_)
            | Expr::Closure { .. }
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::Array { .. }
            | Expr::List { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Text { .. }
            | Expr::Join(_)
            | Expr::Try { .. }
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Return(_)
            | Expr::Panic(_) => false,
        }
    }

    /// Whether a call of a function or of a value can run code that changes the variable. Only an
    /// operation runs a clause, and a call that has no effects cannot reach one.
    fn call_changes(&self, effects: &Effects) -> bool {
        let is_pure = effects.row.is_pure();
        match self.changers {
            Changers::Block => false,
            Changers::Clauses => !is_pure,
            Changers::Closures => true,
        }
    }

    fn built_in_changes(&self, function: BuiltIn, effects: &Effects) -> bool {
        let is_pure = effects.row.is_pure();
        let calls = matches!(
            function,
            BuiltIn::ArraySortBy
                | BuiltIn::Collection(
                    CollectionOperation::ArrayPlaces | CollectionOperation::MapFind
                )
                | BuiltIn::Async(_)
                | BuiltIn::HttpCallHandler
                | BuiltIn::CatchPanic
        );
        match self.changers {
            Changers::Block => false,
            Changers::Clauses => !is_pure || function.has_effects(),
            Changers::Closures => !is_pure || calls,
        }
    }
}
