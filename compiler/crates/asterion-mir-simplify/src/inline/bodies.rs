//! The functions whose code can come to their calls.

use std::collections::BTreeMap;

use asterion_abi::RuntimeFunction;
use asterion_mir::blocks;
use asterion_mir::{
    Block, Convention, Function, FunctionId, Local, LocalId, Statement, Static, Value,
};

use crate::fresh;
use crate::loops::wanted;
use crate::uses::Uses;

/// How many statements a function can have to come to each of its calls.
pub(super) const SMALL: usize = 48;

/// How many it can have to come where a variable of a loop holds it (`loops/held.rs`).
const STEP: usize = 400;

/// A function that can come to the place of its calls.
pub(crate) struct Body {
    pub(super) parameters: Vec<LocalId>,
    pub(super) locals: Vec<Local>,
    pub(super) code: Block,
    /// For each parameter, whether the code hands it over.
    pub(super) handed_over: Vec<bool>,
    /// Whether it is larger than others, and comes only where a variable of a loop holds it.
    pub(super) is_large: bool,
    pub(crate) loops: usize,
    /// The variable with the array that it fills in a loop and gives back.
    pub(crate) fills: Option<LocalId>,
}

/// Whether functions call each other in a circle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Circle {
    Alone,
    WithOthers,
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

/// What a function is for its callers, if its code can come to them. A step of a loop makes the next one, so it is in a
/// circle with others or with itself.
pub(crate) fn body_of(
    function: &Function,
    id: FunctionId,
    circle: Circle,
    statics: &[Static],
) -> Option<Body> {
    let Block(statements) = &function.body;
    // A function that gives back two words has a call that takes the second word right after it.
    // Putting its code at the call leaves that word unread.
    if !function.further.is_empty() {
        return None;
    }
    let mut loops = 0;
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        loops += usize::from(matches!(statement, Statement::Loop(..)));
        if !can_move(statement, id) {
            return None;
        }
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    let most = match circle {
        Circle::Alone if loops == 0 => SMALL,
        Circle::Alone | Circle::WithOthers => STEP,
    };
    let size = fresh::size(statements, most);
    if function.convention == Convention::Entry || size > most {
        return None;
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
        is_large: size > SMALL,
        loops,
        fills: if loops > 0 {
            wanted::given_back(function, statics)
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
