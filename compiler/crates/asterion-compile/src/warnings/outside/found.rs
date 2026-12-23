//! What the walk over a function finds, and what it knows about the rest of the program (TYP-65).

use asterion_resolve::Program;
use asterion_span::{ItemId, NodeId, Symbol, UnorderedMap};

use crate::warnings::outside::table::{Danger, Source, Table};
use crate::warnings::outside::taint::Root;

/// What the walks know about the program.
pub(crate) struct Known<'program> {
    pub(crate) program: Program<'program>,
    pub(crate) table: Table,
    /// The summaries of the functions that were walked, except those that call themselves.
    pub(crate) summaries: UnorderedMap<ItemId, Summary>,
    /// Functions whose first parameter a function of the standard library gives a value from
    /// outside, as `route.get` gives a request.
    pub(crate) requests: UnorderedMap<ItemId, Source>,
    /// Functions that answer requests with a `receive` of `deriving (Remote)`, and the effects
    /// whose operations get their arguments from the request there.
    pub(crate) handlers: UnorderedMap<ItemId, Vec<ItemId>>,
}

/// An operation that panics for some values.
#[derive(Debug, Clone)]
pub(crate) struct Sink {
    /// The function with the operation.
    pub(crate) item: ItemId,
    /// The operation.
    pub(crate) node: NodeId,
    /// The value that can make it panic.
    pub(crate) operand: NodeId,
    /// The name of that value, if it is a variable.
    pub(crate) name: Option<Symbol>,
    pub(crate) danger: Danger,
    /// The function that gives `None` instead, if there is one.
    pub(crate) safe: Option<String>,
}

/// The call that brought a value into the function with the operation.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Through {
    pub(crate) callee: ItemId,
    pub(crate) caller: ItemId,
}

/// A parameter whose value reaches an operation without a check.
#[derive(Debug, Clone)]
pub(crate) struct Reach {
    pub(crate) parameter: usize,
    pub(crate) sink: Sink,
    pub(crate) through: Option<Through>,
}

/// What a call of a function does with the values from outside that it gets.
#[derive(Debug, Clone, Default)]
pub(crate) struct Summary {
    /// The parameters whose values its result has.
    pub(crate) returns: Vec<usize>,
    /// Where a value from outside in its result comes from.
    pub(crate) gives: Option<Source>,
    pub(crate) reaches: Vec<Reach>,
}

/// A value from outside that reaches an operation without a check.
#[derive(Debug, Clone)]
pub(crate) struct Warning {
    pub(crate) sink: Sink,
    pub(crate) source: Source,
    pub(crate) through: Option<Through>,
}

/// What the walk over one function found.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub(crate) summary: Summary,
    pub(crate) warnings: Vec<Warning>,
}

impl Summary {
    /// Notes that the result has the value of `root`.
    pub(crate) fn give(&mut self, root: Root) {
        match root {
            Root::Source(source) => {
                self.gives.get_or_insert(source);
            }
            Root::Parameter(parameter) => {
                if !self.returns.contains(&parameter) {
                    self.returns.push(parameter);
                }
            }
        }
    }
}
