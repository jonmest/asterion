//! Operators and positions in arrays, and what happens when a value from outside reaches an
//! operation that panics for some values (TYP-65).

use asterion_resolve::{BinaryOperator, Expr, ExprId};

use crate::warnings::outside::found::{Reach, Sink, Through, Warning};
use crate::warnings::outside::table::Danger;
use crate::warnings::outside::taint::{Root, Step, Taint};
use crate::warnings::outside::walk::Walk;

/// An operation, and the value that can make it panic.
#[derive(Debug, Clone, Copy)]
pub(crate) struct At {
    pub(crate) operation: ExprId,
    pub(crate) operand: ExprId,
}

impl Walk<'_, '_> {
    pub(crate) fn binary(
        &mut self,
        operator: BinaryOperator,
        [left, right]: [ExprId; 2],
        id: ExprId,
    ) -> Taint {
        let left_taint = self.expr(left);
        let right_taint = self.expr(right);
        match operator {
            BinaryOperator::Equal
            | BinaryOperator::NotEqual
            | BinaryOperator::Less
            | BinaryOperator::LessOrEqual
            | BinaryOperator::Greater
            | BinaryOperator::GreaterOrEqual => {
                self.origins.look(&left_taint);
                self.origins.look(&right_taint);
                Taint::default()
            }
            BinaryOperator::Or
            | BinaryOperator::And
            | BinaryOperator::Range
            | BinaryOperator::RangeInclusive => Taint::default(),
            BinaryOperator::Add | BinaryOperator::Subtract | BinaryOperator::Multiply => {
                left_taint.whole().with(&right_taint.whole())
            }
            BinaryOperator::Divide => {
                if self.is_whole_number(right) {
                    self.sink(
                        At {
                            operation: id,
                            operand: right,
                        },
                        &right_taint,
                        Danger::Zero,
                        Some("try_div"),
                    );
                }
                left_taint.whole().with(&right_taint.whole())
            }
            // A remainder is smaller than its divisor, as in `items[i % items.len()]`.
            BinaryOperator::Remainder => {
                if self.is_whole_number(right) {
                    self.sink(
                        At {
                            operation: id,
                            operand: right,
                        },
                        &right_taint,
                        Danger::Zero,
                        Some("try_rem"),
                    );
                }
                Taint::default()
            }
        }
    }

    pub(crate) fn index(&mut self, id: ExprId, value: ExprId, position: ExprId) -> Taint {
        let array = self.expr(value);
        let taint = self.expr(position);
        if self.is_array(value) {
            self.sink(
                At {
                    operation: id,
                    operand: position,
                },
                &taint,
                Danger::Position,
                Some("get"),
            );
        }
        self.origins.take(&array, Step::Item)
    }

    /// The value that a place has before `a += b`. What can go wrong with its positions is said
    /// about the assignment.
    // [EXP-54]
    pub(crate) fn current(&self, place: ExprId) -> Taint {
        let content = &self.code.body.expressions[place].content;
        if let Expr::Local(local) = content {
            return self.locals.get(local).cloned().unwrap_or_default();
        }
        Taint::default()
    }

    /// `name = value` and `items[position] = value`.
    pub(crate) fn assign(&mut self, place: ExprId, value: ExprId) {
        let taint = self.expr(value);
        let content = &self.code.body.expressions[place].content;
        // The new value replaces the old one. Where the change is in a branch, the old value may
        // still be there after it, which the walk does not see, and so says nothing.
        if let Expr::Local(local) = content {
            self.locals.insert(*local, taint);
            return;
        }
        if let Expr::Index {
            value: array,
            position,
        } = content
        {
            self.expr(*array);
            let at = self.expr(*position);
            if self.is_array(*array) {
                self.sink(
                    At {
                        operation: place,
                        operand: *position,
                    },
                    &at,
                    Danger::Position,
                    Some("checked_set"),
                );
            }
            return;
        }
        self.expr(place);
    }

    /// Notes an operation that panics for some values of `operand`, if its value is from outside
    /// and the code did not look at it.
    pub(crate) fn sink(&mut self, at: At, taint: &Taint, danger: Danger, safe: Option<&str>) {
        let At { operation, operand } = at;
        let roots = self.origins.unchecked(taint);
        if roots.is_empty() {
            return;
        }
        let body = self.code.body;
        let name = if let Expr::Local(local) = body.expressions[operand].content {
            Some(body.locals[local].name)
        } else {
            None
        };
        let sink = Sink {
            item: self.code.item,
            node: body.expressions[operation].node,
            operand: body.expressions[operand].node,
            name,
            danger,
            safe: safe.map(str::to_owned),
        };
        self.reached(&roots, &sink, None);
    }

    /// Notes that the values of `roots` reach `sink`: a warning for a value from outside, and a
    /// part of the summary for a parameter.
    pub(crate) fn reached(&mut self, roots: &[Root], sink: &Sink, through: Option<Through>) {
        let mut warned = false;
        for root in roots {
            match *root {
                Root::Source(source) => {
                    if !warned {
                        warned = true;
                        self.found.warnings.push(Warning {
                            sink: sink.clone(),
                            source,
                            through,
                        });
                    }
                }
                Root::Parameter(parameter) => self.found.summary.reaches.push(Reach {
                    parameter,
                    sink: sink.clone(),
                    through,
                }),
            }
        }
    }
}
