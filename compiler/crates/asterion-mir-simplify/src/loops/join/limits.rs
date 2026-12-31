//! Lets a joined loop leave where the array that went away would have been too large, which is a panic (TYP-60).

use asterion_abi::NumberType;
use asterion_mir::{
    Block, Compared, Comparison, LabelId, LocalId, Operator, Statement, Unfit, Value,
};

use crate::loops::counted::{self, Counted, Rounds};
use crate::loops::join::pass::Joiner;
use crate::loops::join::region::Region;
use crate::loops::join::scan::{Mark, Scan};
use crate::loops::join::stage::Stage;

/// The most elements of an array on the native target.
const MOST_ELEMENTS: u64 = 268_435_452;

/// What a joined loop does so that it has no more elements than an array.
#[derive(Debug, Default)]
pub(super) struct Counting {
    /// Whether it does something. Then it can leave, and the loops run again as they were.
    pub(super) runs_again: bool,
    /// What runs right before the loop.
    pub(super) asks: Vec<Statement>,
    /// The start of a variable that counts the elements, and what each element does with it.
    pub(super) start: Vec<Statement>,
    pub(super) each: Vec<Statement>,
}

/// How many elements an array gets at most.
enum Limit {
    /// As many as another array has.
    Array,
    /// One in each round.
    Rounds(Rounds),
    /// Nobody knows.
    Unknown,
}

impl Joiner<'_> {
    /// What the loop needs that goes on without the array of a stage. `None` if there are too many locals.
    pub(super) fn limited(&mut self, region: &Region, stage: &Stage) -> Option<Counting> {
        match self.limit(region, stage) {
            Limit::Array => Some(Counting::default()),
            Limit::Rounds(rounds) => Some(Counting {
                runs_again: true,
                asks: self.ask_before(region.again, rounds)?,
                ..Counting::default()
            }),
            Limit::Unknown => self.counter(region.again),
        }
    }

    fn limit(&self, region: &Region, stage: &Stage) -> Limit {
        if stage.added.loops > 1 {
            return Limit::Unknown;
        }
        if !region.arrays.is_empty() {
            // It gets at most as many elements as the array before it.
            return Limit::Array;
        }
        let filling = region.work.get(stage.filling);
        let Some((Statement::Loop(_, Block(body)), Counted { rounds, .. })) =
            filling.and_then(|filling| Some((filling, counted::counted(filling, self.fixed)?)))
        else {
            return Limit::Unknown;
        };
        let is_array = matches!(rounds, Rounds::UpTo { end, .. }
            if matches!(self.fixed.value(end), Some(Value::Length(_))));
        if Scan::of(body).has(Mark::Loops) {
            Limit::Unknown
        } else if is_array {
            Limit::Array
        } else {
            Limit::Rounds(rounds)
        }
    }

    /// Leaves the joined loop before it begins, if it would have more rounds than an array has elements.
    fn ask_before(&mut self, again: LabelId, rounds: Rounds) -> Option<Vec<Statement>> {
        match rounds {
            // If the loop has no round, the number of its rounds goes around, so then it leaves as well.
            Rounds::UpTo { at, end } => {
                let rounds = self.number("rounds")?;
                let value = wrapping(Operator::Subtract, end, at);
                let mut asks = vec![Statement::Let(rounds, value)];
                asks.extend(self.leave_if(again, Comparison::Greater, rounds)?);
                Some(asks)
            }
            // The step of a range is never zero, and what is left is a multiple of it. Nothing says so here, and
            // otherwise the loop would not end.
            Rounds::By { left, step } => {
                let [zero, has_step] = [self.number("zero")?, self.number("has_step")?];
                let [others, whole] = [self.number("others")?, self.number("whole")?];
                let is_whole = self.number("is_whole")?;
                let unless = |condition| Statement::If {
                    condition,
                    then: Block::default(),
                    otherwise: Block(vec![Statement::Break(again)]),
                };
                let mut asks = vec![
                    Statement::Let(zero, Value::Number(0)),
                    Statement::Let(has_step, compared(Comparison::NotEqual, step, zero)),
                    unless(has_step),
                    Statement::Let(others, divided(left, step)),
                    Statement::Let(whole, wrapping(Operator::Multiply, others, step)),
                    Statement::Let(is_whole, compared(Comparison::Equal, whole, left)),
                    unless(is_whole),
                ];
                asks.extend(self.leave_if(again, Comparison::GreaterOrEqual, others)?);
                Some(asks)
            }
        }
    }

    /// Leaves the joined loop if a number is too large for the length of an array.
    fn leave_if(
        &mut self,
        again: LabelId,
        is_more: Comparison,
        number: LocalId,
    ) -> Option<[Statement; 3]> {
        let [most, is_full] = [self.number("most")?, self.number("is_full")?];
        Some([
            Statement::Let(most, Value::Number(MOST_ELEMENTS)),
            Statement::Let(is_full, compared(is_more, number, most)),
            Statement::If {
                condition: is_full,
                then: Block(vec![Statement::Break(again)]),
                otherwise: Block::default(),
            },
        ])
    }

    fn counter(&mut self, again: LabelId) -> Option<Counting> {
        let [zero, count] = [self.number("zero")?, self.number("count")?];
        let [one, next] = [self.number("one")?, self.number("next")?];
        let start = vec![
            Statement::Let(zero, Value::Number(0)),
            Statement::Let(count, Value::Copy(zero)),
        ];
        let mut each = vec![
            Statement::Let(one, Value::Number(1)),
            Statement::Let(next, wrapping(Operator::Add, count, one)),
            Statement::Set(count, next),
        ];
        each.extend(self.leave_if(again, Comparison::Greater, next)?);
        Some(Counting {
            runs_again: true,
            start,
            each,
            ..Counting::default()
        })
    }
}

fn wrapping(operator: Operator, left: LocalId, right: LocalId) -> Value {
    Value::Wrapping {
        operator,
        number: NumberType::U64,
        left,
        right,
    }
}

/// A division whose divisor is not zero.
fn divided(left: LocalId, right: LocalId) -> Value {
    Value::Arithmetic {
        operator: Operator::Divide,
        number: NumberType::U64,
        left,
        right,
        unfit: Unfit::Panics(None),
    }
}

fn compared(operator: Comparison, left: LocalId, right: LocalId) -> Value {
    Value::Compare {
        operator,
        compared: Compared::Number(NumberType::U64),
        left,
        right,
    }
}
