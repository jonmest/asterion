//! The functions whose code can come to their calls.

use std::collections::BTreeMap;

use asterion_abi::RuntimeFunction;
use asterion_mir::blocks;
use asterion_mir::{Block, Convention, Function, FunctionId, Local, LocalId, Statement, Value};

use crate::fresh;
use crate::loops::wanted;
use crate::uses::Uses;

/// How many statements a function can have to come to each of its calls.
pub(super) const SMALL: usize = 48;

/// A function that can come to the place of its calls.
pub(crate) struct Body {
    pub(super) parameters: Vec<LocalId>,
    pub(super) locals: Vec<Local>,
    pub(super) code: Block,
    /// For each parameter, whether the code hands it over.
    pub(super) handed_over: Vec<bool>,
    /// How many panics it has, each of which stops all that is around it.
    pub(super) panics: usize,
    pub(crate) loops: usize,
    /// The variable with the array that it fills in a loop and gives back.
    pub(crate) fills: Option<LocalId>,
}

/// The functions whose code can come to a call.
pub(crate) struct Bodies<'program> {
    /// Those of the other groups.
    pub(crate) others: &'program dyn Fn(FunctionId) -> Option<&'program Body>,
    /// Those that are done in the same group.
    pub(crate) own: BTreeMap<FunctionId, Body>,
}

impl Bodies<'_> {
    pub(crate) fn get(&self, id: FunctionId) -> Option<&Body> {
        self.own.get(&id).or_else(|| (self.others)(id))
    }
}

/// What a function is for its callers, if its code can come to them.
pub(crate) fn body_of(function: &Function, id: FunctionId) -> Option<Body> {
    let Block(statements) = &function.body;
    if function.convention == Convention::Entry || fresh::size(statements, SMALL) > SMALL {
        return None;
    }
    let (mut panics, mut loops) = (0, 0);
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        panics += usize::from(matches!(statement, Statement::Panic(..)));
        loops += usize::from(matches!(statement, Statement::Loop(..)));
        if !can_move(statement, id) {
            return None;
        }
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    let uses = Uses::of(function);
    let parameters = function.parameters.iter();
    Some(Body {
        parameters: function.parameters.clone(),
        locals: function.locals.clone(),
        code: function.body.clone(),
        handed_over: parameters
            .map(|parameter| uses.of_local(*parameter).is_handed_over)
            .collect(),
        panics,
        loops,
        fills: if loops > 0 {
            wanted::given_back(function)
        } else {
            None
        },
    })
}

/// Whether a statement means the same in another function.
fn can_move(statement: &Statement, id: FunctionId) -> bool {
    if let Statement::Let(_, Value::Runtime(function, _)) = statement {
        // The turn of a clause goes back at every end of its function (`panics.rs` of `asterion-mir-counts`).
        let turns = [RuntimeFunction::TurnTake, RuntimeFunction::TurnGive];
        return !turns.contains(function);
    }
    if let Statement::Let(_, Value::Call(function, _, _)) = statement {
        return *function != id;
    }
    !matches!(statement, Statement::SetGlobal(..))
}
