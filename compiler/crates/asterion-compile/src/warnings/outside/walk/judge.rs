//! Whether a value from outside that reaches an operation can make it panic (TYP-65).

use std::ops::RangeInclusive;

use asterion_resolve::{Expr, ExprId};

use crate::warnings::outside::found::{Reach, Sink, Through, Warning};
use crate::warnings::outside::possible::{Facts, Known, Limit, NumberId, Seen};
use crate::warnings::outside::table::Danger;
use crate::warnings::outside::taint::{Doubt, Root, Taint};
use crate::warnings::outside::walk::follow::{Learned, Walk};

/// An operation, and the value that can make it panic.
#[derive(Debug, Clone)]
pub(crate) struct At {
    pub(crate) operation: ExprId,
    pub(crate) operand: ExprId,
    pub(crate) danger: Danger,
    /// What the value needs, so that it does not.
    pub(crate) needs: Needs,
}

/// What a value needs so that an operation does not panic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Needs {
    /// Something is compared with it, whatever that says. This is for texts, and for two numbers of
    /// which one has to be larger.
    Comparison,
    NotZero,
    /// It is one of these numbers.
    In(RangeInclusive<i128>),
    /// It is compared with a length, or is smaller than this one. `most` says whether it can be the
    /// position behind the last element.
    Limited {
        most: Limit,
        len: Option<usize>,
    },
}

impl Walk<'_, '_> {
    /// Notes an operation that panics for some values of `operand`, if its value is from outside
    /// and no comparison on the way excludes them.
    pub(super) fn sink(&mut self, at: &At, taint: &Taint, safe: Option<&str>) {
        let At {
            operation,
            operand,
            danger,
            needs,
        } = at;
        let (operation, operand) = (*operation, *operand);
        let roots = self.open_roots(taint, needs, None);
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
            danger: *danger,
            safe: safe.map(str::to_owned),
        };
        for root in &roots {
            if let Root::Parameter(parameter) = *root {
                let reach = self.reach_of(parameter, taint, &sink, needs);
                self.found.summary.add(reach);
            }
        }
        self.warn(&roots, taint, &sink, None);
    }

    /// Where the value came in, if it is from outside and can be what makes an operation panic that
    /// needs this. `known` is what the way to the operation says besides.
    pub(super) fn open_roots(
        &self,
        taint: &Taint,
        needs: &Needs,
        known: Option<&Known>,
    ) -> Vec<Root> {
        if self.facts.is_ended() {
            return Vec::new();
        }
        let is_open = match (needs, &taint.numbers[..]) {
            (Needs::Comparison, _) | (_, []) => !self.origins.is_compared(taint),
            (_, numbers) => numbers
                .iter()
                .any(|number| self.is_open(*number, needs, known)),
        };
        if is_open {
            self.origins.roots(taint)
        } else {
            Vec::new()
        }
    }

    /// Whether a number can be one that makes an operation panic, by what is known here. In a closure,
    /// the comparisons after it count as well: nobody knows when it runs.
    fn is_open(&self, number: NumberId, needs: &Needs, known: Option<&Known>) -> bool {
        let mut facts = self.facts.clone();
        if let Some(known) = known {
            self.values.learn(number, known, &mut facts);
        }
        let later = self.learned.get(self.later.clone()).unwrap_or_default();
        let mut later = later.iter();
        !self.is_enough(number, needs, &facts)
            && later.all(
                |Learned {
                     number: other,
                     known,
                 }| {
                    let mut facts = facts.clone();
                    self.values.learn(*other, known, &mut facts);
                    !self.is_enough(number, needs, &facts)
                },
            )
    }

    /// Whether these facts say that the number has what is needed, or that nobody can say.
    fn is_enough(&self, number: NumberId, needs: &Needs, facts: &Facts) -> bool {
        let seen = Seen {
            facts,
            origins: &self.origins,
            unknown_from: Doubt::Numbers,
        };
        let numbers = self.values.numbers(number, seen);
        match needs {
            Needs::Comparison => false,
            Needs::NotZero => numbers.is_none_or(|numbers| !numbers.has(0)),
            Needs::In(range) => numbers.is_none_or(|numbers| numbers.is_in(range)),
            Needs::Limited { most, len } => self.values.is_limited(number, *most, *len, seen),
        }
    }

    /// A parameter whose value reaches `sink`, for the calls of the function.
    fn reach_of(&self, parameter: usize, taint: &Taint, sink: &Sink, needs: &Needs) -> Reach {
        let part = match taint.numbers[..] {
            [number] => self.carried(number, self.seen()),
            _ => None,
        };
        Reach {
            parameter,
            part: part.filter(|part| part.parameter == parameter),
            needs: needs.clone(),
            sink: sink.clone(),
            through: None,
        }
    }

    /// Notes that the values of `roots` reach `sink`: a warning for a value from outside.
    pub(super) fn warn(
        &mut self,
        roots: &[Root],
        taint: &Taint,
        sink: &Sink,
        through: Option<Through>,
    ) {
        let mut sources = roots.iter().filter_map(|root| match root {
            Root::Source(source) => Some(*source),
            Root::Parameter(_) => None,
        });
        if let Some(source) = sources.next() {
            self.found.warnings.push(Warning {
                sink: sink.clone(),
                source,
                through,
                is_compared: self.origins.is_compared(taint),
            });
        }
    }
}
