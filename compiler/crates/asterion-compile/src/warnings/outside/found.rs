//! What the walk over a function finds, and what it knows about the rest of the program (TYP-65).

use asterion_resolve::Program;
use asterion_span::{ItemId, NodeId, Symbol, UnorderedMap};

use crate::warnings::outside::possible::{self, Numbers};
use crate::warnings::outside::table::{Danger, Source, Table};
use crate::warnings::outside::taint::{Doubt, Path, Root};
use crate::warnings::outside::walk::Needs;

/// What the walks know about the program.
pub(crate) struct Known<'program> {
    pub(crate) program: Program<'program>,
    pub(crate) table: Table,
    /// The summaries of the functions that were walked, except those that call themselves.
    pub(crate) summaries: UnorderedMap<ItemId, Summary>,
    /// Functions whose first parameter a function of the standard library gives a value from
    /// outside, as `route.get` gives a request.
    pub(crate) requests: UnorderedMap<ItemId, Source>,
    /// The operations of effects that pass on values from outside.
    pub(crate) operations: Operations,
    /// The values outside of functions that are a whole number.
    pub(crate) constants: UnorderedMap<ItemId, i128>,
    /// `Result` and `Option`.
    pub(crate) wrappers: Vec<ItemId>,
}

/// An operation of an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Asked {
    pub(crate) effect: ItemId,
    pub(crate) name: Symbol,
}

/// Which way a value goes through an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// From the code that performs it to the clause of its handler.
    In,
    /// From `resume` back to that code.
    Out,
}

/// The operations whose arguments or results come from outside somewhere in the program, so that nobody
/// knows it of the clause or of the code that gets them.
#[derive(Debug, Clone, Default)]
pub(crate) struct Operations {
    arguments: UnorderedMap<Asked, Source>,
    results: UnorderedMap<Asked, Source>,
}

impl Operations {
    pub(crate) fn source(&self, asked: Asked, way: Way) -> Option<Source> {
        let found = match way {
            Way::In => &self.arguments,
            Way::Out => &self.results,
        };
        found.get(&asked).copied()
    }

    /// Adds a value, and says whether it is the first one there.
    pub(crate) fn add(&mut self, met: Met) -> bool {
        if self.source(met.asked, met.way).is_some() {
            return false;
        }
        let found = match met.way {
            Way::In => &mut self.arguments,
            Way::Out => &mut self.results,
        };
        found.insert(met.asked, met.source);
        true
    }
}

/// A value from outside that goes through an operation, and that nobody compared before.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Met {
    pub(crate) asked: Asked,
    pub(crate) way: Way,
    pub(crate) source: Source,
}

/// A parameter that a function gives to an operation as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Given {
    pub(crate) parameter: usize,
    pub(crate) asked: Asked,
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

/// A number that was read from a parameter, and what is known about it in the function.
#[derive(Debug, Clone)]
pub(crate) struct Carried {
    pub(crate) parameter: usize,
    /// The way from the parameter to it.
    pub(crate) path: Path,
    /// The numbers of its type.
    pub(crate) of_type: Numbers,
    pub(crate) known: possible::Known,
}

/// A parameter whose value reaches an operation that panics for some of the values that it can have
/// there.
#[derive(Debug, Clone)]
pub(crate) struct Reach {
    pub(crate) parameter: usize,
    /// The number that reaches it. `None` if it is calculated, or no number.
    pub(crate) part: Option<Carried>,
    pub(crate) needs: Needs,
    pub(crate) sink: Sink,
    pub(crate) through: Option<Through>,
}

/// What a function gives back at one of its ends.
#[derive(Debug, Clone)]
pub(crate) struct Returned {
    /// Where the values from outside in it come from.
    pub(crate) roots: Vec<Root>,
    /// Whether the function compared it.
    pub(crate) is_compared: bool,
    /// If it is a whole number: which one it can be.
    pub(crate) number: Option<possible::Known>,
}

/// What a call of a function does with the values from outside that it gets.
#[derive(Debug, Clone, Default)]
pub(crate) struct Summary {
    pub(crate) returned: Vec<Returned>,
    pub(crate) reaches: Vec<Reach>,
    pub(crate) given: Vec<Given>,
    /// What is known about the parameters where the result is `true`, `Ok`, or `Some`, or whatever it
    /// is if it is none of these. `None` if it never is.
    pub(crate) yes: Option<Vec<Carried>>,
    /// The same where it is not.
    pub(crate) no: Option<Vec<Carried>>,
    /// Whether these say more than what is known after every call.
    pub(crate) is_judged: bool,
    /// The parts of parameters that were compared with something that is not known.
    pub(crate) doubted: Vec<Doubted>,
}

impl Summary {
    /// Adds a parameter that reaches an operation. If the same part of it does already on another way,
    /// it can be what it is on one of both. So a function that calls another one twice does not know
    /// twice as much, and one that calls that one does not know four times as much.
    pub(crate) fn add(&mut self, reach: Reach) {
        let path = |reach: &Reach| reach.part.as_ref().map(|part| part.path.clone());
        let known = self.reaches.iter_mut().find(|known| {
            known.parameter == reach.parameter
                && (known.sink.item, known.sink.node) == (reach.sink.item, reach.sink.node)
                && path(known) == path(&reach)
        });
        let Some(known) = known else {
            self.reaches.push(reach);
            return;
        };
        if let (Some(known), Some(more)) = (&mut known.part, &reach.part) {
            known.known.numbers = known.known.numbers.or(&more.known.numbers);
            known.known.limit = known.known.limit.or(more.known.limit);
        }
    }
}

/// A part of a parameter that was compared with something that is not known.
#[derive(Debug, Clone)]
pub(crate) struct Doubted {
    pub(crate) parameter: usize,
    /// The way from the parameter to it.
    pub(crate) path: Path,
    pub(crate) doubt: Doubt,
}

/// A value from outside that reaches an operation without a check.
#[derive(Debug, Clone)]
pub(crate) struct Warning {
    pub(crate) sink: Sink,
    pub(crate) source: Source,
    pub(crate) through: Option<Through>,
    /// Whether something was compared with it, which does not help.
    pub(crate) is_compared: bool,
}

/// What the walk over one function found.
#[derive(Debug, Default)]
pub(crate) struct Found {
    pub(crate) summary: Summary,
    pub(crate) warnings: Vec<Warning>,
    pub(crate) met: Vec<Met>,
}
