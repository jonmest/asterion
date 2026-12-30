//! Operators and positions in arrays, and what a comparison says about the numbers in it (TYP-65).

use std::mem;

use asterion_resolve::{BinaryOperator, Expr, ExprId, Literal};

use crate::warnings::outside::possible::{
    Comparison, Condition, Known, Limit, NumberId, Operation, Turned, With,
};
use crate::warnings::outside::table::Danger;
use crate::warnings::outside::taint::{Doubt, Size, Step, Taint};
use crate::warnings::outside::walk::follow::{Learned, Walk};
use crate::warnings::outside::walk::judge::{At, Needs};

/// A side of a comparison.
struct Side {
    number: NumberId,
    /// The number that is written there, if it is one.
    written: Option<i128>,
    /// What it is for the other side if it is none.
    with: With,
}

impl Walk<'_, '_> {
    pub(super) fn binary(
        &mut self,
        operator: BinaryOperator,
        [left, right]: [ExprId; 2],
        id: ExprId,
    ) -> Taint {
        if let Some((comparison, turned)) = Comparison::of(operator) {
            return self.comparison(comparison, turned, [left, right]);
        }
        let operation = match operator {
            BinaryOperator::And => return self.both(operator, Turned::No, id),
            BinaryOperator::Or => return self.both(operator, Turned::Yes, id),
            BinaryOperator::Range
            | BinaryOperator::RangeInclusive
            | BinaryOperator::Equal
            | BinaryOperator::NotEqual
            | BinaryOperator::Less
            | BinaryOperator::LessOrEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterOrEqual => {
                self.expr(left);
                self.expr(right);
                return Taint::default();
            }
            BinaryOperator::Add => Operation::Add,
            BinaryOperator::Subtract => Operation::Subtract,
            BinaryOperator::Multiply => Operation::Multiply,
            BinaryOperator::Divide => Operation::Divide,
            BinaryOperator::Remainder => Operation::Remainder,
        };
        let left = self.expr(left);
        let divisor = right;
        let right = self.expr(divisor);
        let safe = match operation {
            Operation::Divide => Some("try_div"),
            Operation::Remainder => Some("try_rem"),
            Operation::Add
            | Operation::Subtract
            | Operation::Multiply
            | Operation::Least
            | Operation::Most => None,
        };
        if safe.is_some() && self.is_whole_number(divisor) {
            let at = At {
                operation: id,
                operand: divisor,
                danger: Danger::Zero,
                needs: Needs::NotZero,
            };
            self.sink(&at, &right, safe);
        }
        let result = self.calculated(operation, [&left, &right], id);
        if operation == Operation::Remainder {
            // A remainder is smaller than its divisor, as in `items[i % items.len()]`.
            return result.without_origins();
        }
        result
    }

    /// The result of a calculation with two values, as the value of the expression `id`.
    pub(super) fn calculated(
        &mut self,
        operation: Operation,
        [left, right]: [&Taint; 2],
        id: ExprId,
    ) -> Taint {
        let mut result = left.whole().with(&right.whole());
        result.numbers = Vec::new();
        result.size = Size::Unknown;
        let ty = self.code.checked.expressions.get(&id).copied();
        let Some(of_type) = self.numbers_of(ty) else {
            return result;
        };
        let parts = [left, right].map(|part| self.number_of(part));
        let number = self.values.calculated(operation, parts, of_type);
        result.with_number(number)
    }

    /// The number of a value.
    pub(super) fn number_of(&mut self, taint: &Taint) -> NumberId {
        let number = self.values.either(&taint.numbers);
        number.unwrap_or_else(|| self.values.unknown())
    }

    /// `a && b`, or `a || b`, which is the opposite of `!a && !b`. A later part runs only after those
    /// before it held, or did not. All parts of `a && b && c` are walked together, because a long one
    /// would otherwise take what is known again for each of them.
    fn both(&mut self, operator: BinaryOperator, turned: Turned, id: ExprId) -> Taint {
        let mut parts = Vec::new();
        let mut first = id;
        while let Expr::Binary {
            operator: other,
            left,
            right,
        } = &self.code.body.expressions[first].content
            && *other == operator
        {
            parts.push(*right);
            first = *left;
        }
        let before = self.facts.clone();
        let mut all = turned.turn(self.expr(first).known());
        self.facts = mem::take(&mut self.facts).and(&all.yes);
        for part in parts.into_iter().rev() {
            let next = turned.turn(self.expr(part).known());
            self.facts = mem::take(&mut self.facts).and(&next.yes);
            all = all.with(&next);
        }
        self.facts = before;
        Taint::condition(turned.turn(all))
    }

    fn comparison(
        &mut self,
        comparison: Comparison,
        turned: Turned,
        [left, right]: [ExprId; 2],
    ) -> Taint {
        let is_number = self.is_whole_number(left) && self.is_whole_number(right);
        let (one, other) = (self.expr(left), self.expr(right));
        self.origins.look(&one);
        self.origins.look(&other);
        if is_number {
            let (one, other) = (self.side(&one), self.side(&other));
            let about_one = self.about(comparison, &one, &other);
            let (mirrored, turned_back) = comparison.mirrored();
            let about_other = turned_back.turn(self.about(mirrored, &other, &one));
            let condition = Condition {
                yes: about_one.yes.and(&about_other.yes),
                no: about_one.no.and(&about_other.no),
            };
            return Taint::condition(turned.turn(condition));
        }
        for (value, written) in [(&one, right), (&other, left)] {
            match self.literal(written) {
                // `is_ready == false`
                Some(Literal::Bool(expected)) => {
                    let known = turned.turn(value.known());
                    return Taint::condition(if *expected { known } else { known.flipped() });
                }
                // A text that is written in the code says nothing about a number in another one.
                Some(Literal::String(_)) => {}
                Some(Literal::Integer { .. } | Literal::Float { .. } | Literal::Char(_)) | None => {
                    self.origins.leave_all_in_doubt(value, Doubt::All);
                }
            }
        }
        Taint::default()
    }

    fn literal(&self, id: ExprId) -> Option<&Literal> {
        let content = &self.code.body.expressions[id].content;
        if let Expr::Literal(literal) = content {
            Some(literal)
        } else {
            None
        }
    }

    fn side(&mut self, taint: &Taint) -> Side {
        let number = self.number_of(taint);
        let origin = self.values.origin(number);
        let is_length = taint.size == Size::IsLength
            || origin.is_some_and(|origin| self.origins.is_length(origin));
        Side {
            number,
            written: self.values.written(number, &self.origins),
            with: if is_length {
                With::Length
            } else {
                With::Something
            },
        }
    }

    /// What the comparison of the number `one` with `other` says about `one`.
    fn about(&mut self, comparison: Comparison, one: &Side, other: &Side) -> Condition {
        if let Some(number) = other.written {
            let [yes, no] = comparison.with_number(number);
            if one.written.is_none() && !self.values.is_followed_back(one.number) {
                self.values.doubt(one.number, &mut self.origins);
            }
            return self.known_if(one.number, &yes, &no);
        }
        if one.written.is_none() {
            // Nobody knows which numbers are left, only on which side of the other one they are.
            self.values.doubt(one.number, &mut self.origins);
        }
        let [yes, no] = comparison.with_other(other.with);
        self.known_if(one.number, &yes, &no)
    }

    /// The condition that says this about a number.
    pub(super) fn known_if(&mut self, number: NumberId, yes: &Known, no: &Known) -> Condition {
        let mut condition = Condition::default();
        self.values.learn(number, yes, &mut condition.yes);
        self.values.learn(number, no, &mut condition.no);
        self.note(&condition);
        condition
    }

    /// Notes what a comparison says, for closures, which can run after it.
    pub(super) fn note(&mut self, condition: &Condition) {
        for facts in [&condition.yes, &condition.no] {
            let learned = facts.iter().map(|(number, known)| Learned {
                number,
                known: known.clone(),
            });
            self.learned.extend(learned);
        }
    }

    pub(super) fn index(&mut self, id: ExprId, value: ExprId, position: ExprId) -> Taint {
        let array = self.expr(value);
        let taint = self.expr(position);
        if self.is_array(value) {
            let at = At {
                operation: id,
                operand: position,
                danger: Danger::Position,
                needs: position_in(&array),
            };
            self.sink(&at, &taint, Some("get"));
        }
        self.origins.take(&array, Step::Item)
    }

    /// The value that a place has before `a += b`. What can go wrong with its positions is said
    /// about the assignment.
    // [EXP-54]
    pub(super) fn current(&self, place: ExprId) -> Taint {
        let content = &self.code.body.expressions[place].content;
        if let Expr::Local(local) = content {
            return self.locals.get(local).cloned().unwrap_or_default();
        }
        Taint::default()
    }

    /// `name = value` and `items[position] = value`.
    pub(super) fn assign(&mut self, place: ExprId, value: ExprId) {
        let taint = self.expr(value);
        let content = &self.code.body.expressions[place].content;
        if let Expr::Local(local) = content {
            self.change(*local, taint);
            return;
        }
        if let Expr::Index {
            value: array,
            position,
        } = content
        {
            let elements = self.expr(*array);
            let taint = self.expr(*position);
            if self.is_array(*array) {
                let at = At {
                    operation: place,
                    operand: *position,
                    danger: Danger::Position,
                    needs: position_in(&elements),
                };
                self.sink(&at, &taint, None);
            }
            return;
        }
        self.expr(place);
    }
}

/// What a position in an array needs.
fn position_in(array: &Taint) -> Needs {
    let len = match array.size {
        Size::Elements(len) => Some(len),
        Size::Unknown | Size::IsLength => None,
    };
    let most = Limit::Below;
    Needs::Limited { most, len }
}
