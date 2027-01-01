//! Gives an array that a loop fills its room before the loop, if the loop adds one element in each round and the number
//! of its rounds is known: then the array never moves to a larger place (decision 0124).
//!
//! ```text
//! empty = array []                       end = length items
//! result = copy empty                    empty = runtime ast_array_with_room(end)
//! end = length items                     result = copy empty
//! loop '1 { .. push(result, ..) .. }     loop '1 { .. push(result, ..) .. }
//! ```

use std::mem;

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_mir::Unfit;
use asterion_mir::{
    Block, Class, Function, Holds, LabelId, Local, LocalId, Operator, Statement, Value,
};
use asterion_mir::{blocks, change};

use crate::loops::counted::{self, Counted, Fixed, Rounds, START};

/// Changes a function.
pub(crate) fn give(function: &mut Function) {
    if !has_empty_array(&function.body) {
        return;
    }
    let mut body = mem::take(&mut function.body);
    function.body = body.clone();
    let fixed = Fixed::of(function);
    let mut giver = Giver {
        fixed: &fixed,
        added: Vec::new(),
        next: function.locals.len(),
    };
    giver.block(&mut body);
    let added = giver.added;
    function.locals.extend(added);
    function.body = body;
}

fn has_empty_array(body: &Block) -> bool {
    let mut given = blocks::values_given(body).into_iter();
    given.any(|(_, value)| is_empty_array(value))
}

fn is_empty_array(value: &Value) -> bool {
    matches!(value, Value::Array(elements) if elements.is_empty())
}

struct Giver<'function> {
    fixed: &'function Fixed<'function>,
    added: Vec<Local>,
    /// The number of the first local that is added.
    next: usize,
}

/// An array that begins empty in a block, whose statements begin at `start`, and the loop that fills it.
struct Filled {
    start: usize,
    at: usize,
    counted: Counted,
}

impl Giver<'_> {
    fn block(&mut self, Block(statements): &mut Block) {
        for statement in statements.iter_mut() {
            for inner in change::inner_blocks(statement) {
                self.block(inner);
            }
        }
        let mut from = 0;
        while let Some(filled) = self.next_filled(statements, from) {
            from = filled.at + 1;
            if let Some(room) = self.room(statements, &filled) {
                from += room.code.len();
                put(statements, &filled, room);
            }
        }
    }

    /// The first array from a position on that a loop in the same block fills.
    fn next_filled(&self, statements: &[Statement], from: usize) -> Option<Filled> {
        (from..statements.len()).find_map(|start| {
            if !matches!(
                statements.get(start),
                Some(Statement::Let(_, Value::Array(_)))
            ) {
                return None;
            }
            let array = counted::empty_array(statements, start)?;
            let is_only_first = statements.get(start).is_some_and(|statement| {
                matches!(statement, Statement::Let(empty, _) if self.fixed.uses.of_local(*empty).reads == 1)
            });
            if !is_only_first {
                return None;
            }
            let after = statements.iter().enumerate().skip(start + START);
            let (at, filling) = after
                .into_iter()
                .find(|(_, statement)| names(statement, array))?;
            let counted = counted::counted(filling, self.fixed)?;
            fills(filling, array, counted.label).then_some(Filled { start, at, counted })
        })
    }

    /// The local that says how many rounds a loop has, after the statements that make it.
    fn room(&mut self, statements: &[Statement], filled: &Filled) -> Option<Room> {
        match filled.counted.rounds {
            Rounds::UpTo { at, end } => {
                let before = statements.iter().take(filled.at);
                let first = before.into_iter().find_map(|statement| {
                    if let Statement::Let(local, Value::Copy(first)) = statement
                        && *local == at
                    {
                        Some(*first)
                    } else {
                        None
                    }
                })?;
                if self.fixed.is_number(first, 0) {
                    return Some(Room {
                        rounds: end,
                        code: Vec::new(),
                    });
                }
                if !self.fixed.uses.is_fixed(first) {
                    return None;
                }
                let rounds = self.number()?;
                // If the loop has no round, this goes around, and nobody gets so much room.
                let code = vec![calculated(rounds, Operator::Subtract, end, first)];
                Some(Room { rounds, code })
            }
            Rounds::By { left, step } => self.divided(left, step),
        }
    }

    /// `left / step + 1`. A step is never zero, but nobody knows that here, and a division by zero would be a panic.
    fn divided(&mut self, left: LocalId, step: LocalId) -> Option<Room> {
        let [rounds, others, one, more] = [
            self.number()?,
            self.number()?,
            self.number()?,
            self.number()?,
        ];
        let others_fit = Value::Arithmetic {
            operator: Operator::Divide,
            number: NumberType::U64,
            left,
            right: step,
            unfit: Unfit::Panics(None),
        };
        let divides = vec![
            Statement::Let(others, others_fit),
            calculated(more, Operator::Add, others, one),
            Statement::Set(rounds, more),
        ];
        let code = vec![
            Statement::Let(one, Value::Number(1)),
            Statement::Declare(rounds),
            Statement::Switch {
                value: step,
                cases: vec![Block(vec![Statement::Set(rounds, one)]), Block(divides)],
            },
        ];
        Some(Room { rounds, code })
    }

    fn number(&mut self) -> Option<LocalId> {
        let local = LocalId(u32::try_from(self.next + self.added.len()).ok()?);
        self.added.push(Local {
            name: "room".to_owned(),
            class: Class::Number,
            site: None,
            holds: Holds::Value,
        });
        Some(local)
    }
}

/// How many elements an array gets room for.
struct Room {
    rounds: LocalId,
    /// The statements that calculate it.
    code: Vec<Statement>,
}

/// Gives a local what a calculation gives that goes around.
fn calculated(local: LocalId, operator: Operator, left: LocalId, right: LocalId) -> Statement {
    let value = Value::Wrapping {
        operator,
        number: NumberType::U64,
        left,
        right,
    };
    Statement::Let(local, value)
}

/// Whether a loop adds one element to an array in each round, and does nothing else with it.
fn fills(filling: &Statement, array: LocalId, label: LabelId) -> bool {
    let Statement::Loop(_, Block(body)) = filling else {
        return false;
    };
    // A round that ends early adds nothing.
    if counted::jumps_to(body, label) != 1 {
        return false;
    }
    let adds = body.windows(2).position(|pair| {
        matches!(pair, [Statement::Let(longer, Value::Runtime(RuntimeFunction::ArrayPushOwned, arguments)),
                Statement::Set(set, from)]
            if arguments.first() == Some(&array) && set == &array && from == longer)
    });
    let others = |(at, statement): (usize, &Statement)| {
        let is_the_one = adds.is_some_and(|adds| at == adds || at == adds + 1);
        !is_the_one && names(statement, array)
    };
    adds.is_some() && !body.iter().enumerate().any(others)
}

/// Whether a statement, or one inside of it, names a local.
fn names(statement: &Statement, local: LocalId) -> bool {
    blocks::locals_of(statement).contains(&local)
        || blocks::inner_blocks(statement)
            .into_iter()
            .any(|Block(inner)| inner.iter().any(|statement| names(statement, local)))
}

/// Moves the start of an array to right before its loop, and gives it room there.
fn put(statements: &mut Vec<Statement>, filled: &Filled, room: Room) {
    let mut start: Vec<Statement> = statements
        .drain(filled.start..filled.start + START)
        .collect();
    if let Some(Statement::Let(_, value)) = start.first_mut() {
        *value = Value::Runtime(RuntimeFunction::ArrayWithRoom, vec![room.rounds]);
    }
    let start: Vec<Statement> = room.code.into_iter().chain(start).collect();
    let before = filled.at.saturating_sub(START);
    statements.splice(before..before, start);
}
