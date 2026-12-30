//! The order of the keys of a map, which the operations that find and put in keys get as evidence for `Ord`
//! (TYP-91, decision 0115).
//!
//! It is their last argument, as a function that nobody calls: the operation itself, with the type of the keys
//! and the evidence. So every step that looks at functions passes the evidence on.

use std::mem;

use asterion_span::ItemId;

use crate::built_in::BuiltIn;
use crate::traits::{Implementation, Used};
use crate::tree::{Body, Expr, ExprId, Literal, Program};
use crate::ty::{Float, Ty};

/// The function of `Ord` that `deriving` writes and that no program can write or call.
const HASH: &str = "_hash";
/// The function of `Ord` that a type writes.
const COMPARE: &str = "compare";

/// How a target finds the keys of a `Map`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundBy {
    /// By their hashes.
    Hash,
    /// Only by their order, as in a `SortedMap`. Nobody can see the difference.
    Order,
}

impl Program {
    /// The program whose maps get the order of their keys where the target needs it. The runtime library
    /// knows that of numbers and texts, so they need no evidence, and what it leads to is left out.
    #[must_use]
    pub fn with_keys_found_by(mut self, by: FoundBy) -> Self {
        let functions = self.functions.iter_mut().map(|function| &mut function.body);
        let tests = self.tests.iter_mut().map(|test| &mut test.body);
        for body in functions.chain(tests) {
            let ids: Vec<ExprId> = body.expressions.iter().map(|(id, _)| id).collect();
            for id in ids {
                without_order(body, id, by);
            }
        }
        self
    }
}

/// Takes the evidence off an operation that does not need it.
fn without_order(body: &mut Body, id: ExprId, by: FoundBy) {
    let Some(order) = order_in(body, &body.expressions[id]) else {
        return;
    };
    let is_known = order.types.first().is_some_and(is_of_the_language);
    if by == FoundBy::Hash && !is_known {
        return;
    }
    let Expr::BuiltIn { arguments, .. } = &mut body.expressions[id] else {
        return;
    };
    let mut left = mem::take(arguments).into_vec();
    let order = left.pop();
    *arguments = left.into();
    if let Some(order) = order {
        body.expressions[order] = Expr::Literal(Literal::Unit);
    }
}

/// Whether the runtime library compares and hashes the values of a type itself.
fn is_of_the_language(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Integer(_) | Ty::Char | Ty::Bool | Ty::String | Ty::Float(Float::F64)
    )
}

/// The order that an operation of a map gets, if this is one.
pub(crate) fn order_in<'body>(body: &'body Body, expr: &Expr) -> Option<&'body Used> {
    let Expr::BuiltIn {
        function: BuiltIn::Collection(operation),
        arguments,
        ..
    } = expr
    else {
        return None;
    };
    let last = arguments.last().filter(|_| operation.takes_order())?;
    // The function that compares comes before it, and is one of a trait or an implementation.
    let Expr::Function(used) = &body.expressions[*last] else {
        return None;
    };
    used.is_order().then_some(used)
}

/// The functions that the runtime library calls for keys, as long as they are looked for.
#[derive(Debug, Default)]
pub(crate) struct OfKeys {
    /// Whether the program has a map whose keys are found by them.
    is_wanted: bool,
    found: Vec<ItemId>,
}

impl OfKeys {
    /// Those found so far, when the first map is.
    pub(crate) fn start(&mut self) -> Vec<ItemId> {
        self.is_wanted = true;
        mem::take(&mut self.found)
    }

    /// Those of an implementation, if it is one of `Ord` and there is a map.
    pub(crate) fn add(&mut self, implementation: &Implementation) -> Vec<ItemId> {
        let members = &implementation.functions;
        if members.iter().any(|member| member.name == HASH) {
            let of_keys = members
                .iter()
                .filter(|member| [HASH, COMPARE].contains(&member.name.as_str()));
            self.found.extend(of_keys.map(|member| member.wanted));
        }
        if self.is_wanted {
            mem::take(&mut self.found)
        } else {
            Vec::new()
        }
    }
}
