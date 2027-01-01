//! What a function of a trait for numbers does with `Self`, in a copy of it for one type (TYP-86).

use crate::built_in::{BuiltIn, Comparison, NumberOperation, WholeOperation};
use crate::copies::made::{Copies, TraitKey};
use crate::pattern::Pattern;
use crate::traits::{Evidence, Implementation, Used};
use crate::tree::{Arm, Body, Effects, Expr, ExprId, Literal};
use crate::ty::{Float, Integer, Number, Ty};

/// Each whole number from 0 to this one is a number of every type with fractions.
const EXACT: i128 = 1 << 24;

/// The type of number that a type is.
pub(super) fn number(ty: &Ty) -> Option<Number> {
    if let Ty::Integer(integer) = ty {
        Some(Number::Integer(*integer))
    } else if let Ty::Float(float) = ty {
        Some(Number::Float(*float))
    } else {
        None
    }
}

/// Whether some code asks for something that only a copy of it knows.
pub(super) fn asks(body: &Body) -> bool {
    let mut expressions = body.expressions.iter();
    expressions.any(|(_, expression)| {
        matches!(
            expression,
            Expr::BuiltIn {
                function: BuiltIn::OfNumber(_),
                ..
            }
        )
    })
}

/// Gives a copy the functions and comparisons of its type of number.
pub(super) fn decide(body: &mut Body, own: Number) {
    let ids: Vec<_> = body.expressions.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Expr::BuiltIn {
            function: BuiltIn::OfNumber(operation),
            arguments,
            ..
        } = body.expressions[id].clone()
            && let Some(decided) = (Decided { body, own }).decided(operation, &arguments)
        {
            body.expressions[id] = decided;
        }
    }
    let ids: Vec<_> = body.expressions.iter().map(|(id, _)| id).collect();
    for id in ids {
        if let Some(taken) = always_taken(body, id) {
            body.expressions[id] = body.expressions[taken].clone();
        }
    }
}

/// The code that an `if` always runs, because each number of the type fits the other one: `to_i64` of
/// an `i32` is the conversion and nothing else.
fn always_taken(body: &Body, id: ExprId) -> Option<ExprId> {
    let Expr::Match { value, arms } = &body.expressions[id] else {
        return None;
    };
    let Expr::Literal(Literal::Bool(is)) = body.expressions[*value] else {
        return None;
    };
    let is = Pattern::Literal(Literal::Bool(is));
    let first = arms.first()?;
    let is_plain = |arm: &&Arm| arm.condition.is_none();
    if body.patterns[first.pattern] == is {
        return Some(first).filter(is_plain).map(|arm| arm.value);
    }
    // The other arm of an `if` is there for everything else.
    let is_bool = matches!(
        body.patterns[first.pattern],
        Pattern::Literal(Literal::Bool(_))
    );
    let second = arms.get(1).filter(|_| is_bool)?;
    Some(second).filter(is_plain).map(|arm| arm.value)
}

impl Copies<'_> {
    /// The number that a number in the code of a generic function is, if the type is known: `2` in
    /// `number * 2` with `N: Integer` is `N.from_u64(2)` (TYP-85).
    pub(super) fn literal(&self, body: &Body, expression: &Expr) -> Option<Literal> {
        let Expr::Call {
            used, arguments, ..
        } = expression
        else {
            return None;
        };
        let [argument] = arguments[..] else {
            return None;
        };
        let Evidence::Implementation { id, .. } = used.evidence.first()? else {
            return None;
        };
        let own = number(&self.all.get(id)?.target)?;
        // A program can write the call itself, as in `u8.from_u64(300)`, which panics.
        match (&body.expressions[argument], own) {
            _ if !self.known.literals.contains(&used.function) => None,
            (Expr::Literal(Literal::Integer(value, _)), Number::Integer(own)) => {
                let (low, high) = own.range();
                let fits = (low..=high).contains(value);
                fits.then_some(Literal::Integer(*value, own))
            }
            (Expr::Literal(Literal::Integer(value, _)), Number::Float(own)) => {
                let is_exact = *value <= EXACT;
                is_exact.then(|| Literal::Float(format!("{value}.0"), own))
            }
            (Expr::Literal(Literal::Float(digits, _)), Number::Float(Float::F64)) => {
                Some(Literal::Float(digits.clone(), Float::F64))
            }
            _ => None,
        }
    }

    /// The functions of implementations for numbers that something asks the evidence for, if only a
    /// copy knows what they do.
    pub(super) fn members(&mut self, all: &[Implementation]) -> Vec<Vec<Option<Used>>> {
        let mut found = Vec::new();
        for implementation in all {
            let is_number = number(&implementation.target).is_some();
            let members = implementation.functions.iter();
            let functions = members.map(|member| {
                let code = *self.written.of_traits.get(&member.used.function)?;
                let is_needed =
                    is_number && self.asked.contains(&member.wanted) && asks(&code.function.body);
                if !is_needed {
                    return None;
                }
                let key = TraitKey {
                    function: member.used.function,
                    implementation: implementation.id,
                    numbers: Box::default(),
                };
                Some(Used {
                    function: self.copy(key, implementation, &[])?,
                    types: Box::default(),
                    evidence: Box::default(),
                    member: None,
                })
            });
            found.push(functions.collect());
        }
        found
    }
}

struct Decided<'body> {
    body: &'body mut Body,
    own: Number,
}

impl Decided<'_> {
    fn decided(&mut self, operation: NumberOperation, arguments: &[ExprId]) -> Option<Expr> {
        let first = arguments.first().copied();
        let function = match (operation, self.own) {
            (NumberOperation::Smallest, own) => return Some(Expr::Literal(smallest(own))),
            (NumberOperation::Largest, own) => return Some(Expr::Literal(largest(own))),
            (NumberOperation::Fits(Number::Integer(to)), own) => {
                return Some(self.fits(own, to, first?));
            }
            (NumberOperation::TakesWhole, Number::Integer(own)) => {
                return Some(self.fits(Number::Integer(Integer::U64), own, first?));
            }
            (NumberOperation::Fits(Number::Float(_)), _)
            | (NumberOperation::TakesWhole, Number::Float(_)) => {
                return Some(Expr::Literal(Literal::Bool(true)));
            }
            (NumberOperation::Infinity, Number::Float(own)) => {
                return Some(Expr::Literal(Literal::Float("Infinity".to_owned(), own)));
            }
            (NumberOperation::Nan, Number::Float(own)) => {
                return Some(Expr::Literal(Literal::Float("NaN".to_owned(), own)));
            }
            (NumberOperation::To(to), own) => return Some(self.converted(own, to, first?)),
            (NumberOperation::FromWhole, own) => {
                return Some(self.converted(Number::Integer(Integer::U64), own, first?));
            }
            (NumberOperation::FromDouble, own) => {
                return Some(self.converted(Number::Float(Float::F64), own, first?));
            }
            (NumberOperation::TextFits, Number::Integer(own)) => {
                return Some(built_in(BuiltIn::Fits(own), &[first?]));
            }
            (NumberOperation::FromText, own) => BuiltIn::Read(own),
            (NumberOperation::Wrapping(operation), Number::Integer(own)) => {
                BuiltIn::Whole(WholeOperation::Wrapping(operation), own)
            }
            (NumberOperation::Checked(operation), Number::Integer(own)) => {
                BuiltIn::Whole(WholeOperation::Checked(operation), own)
            }
            (NumberOperation::Saturating(operation), Number::Integer(own)) => {
                BuiltIn::Whole(WholeOperation::Saturating(operation), own)
            }
            (NumberOperation::Pow, Number::Integer(own)) => {
                BuiltIn::Whole(WholeOperation::Pow, own)
            }
            (NumberOperation::TryPow, Number::Integer(own)) => {
                BuiltIn::Whole(WholeOperation::TryPow, own)
            }
            (NumberOperation::Bits(operation), Number::Integer(own)) => {
                BuiltIn::Bits(operation, own)
            }
            (NumberOperation::Count(operation), Number::Integer(own)) => {
                BuiltIn::Count(operation, own)
            }
            (NumberOperation::Float(operation), Number::Float(own)) => {
                BuiltIn::Float(operation, own)
            }
            // The traits only ask this of the types that have it.
            _ => return None,
        };
        Some(built_in(function, arguments))
    }

    /// A number in another type, which it fits.
    fn converted(&self, from: Number, to: Number, value: ExprId) -> Expr {
        if from == to {
            return self.body.expressions[value].clone();
        }
        let function = match to {
            Number::Integer(to) if !always_fits(from, to) => BuiltIn::Narrow(from, to),
            Number::Integer(_) | Number::Float(_) => BuiltIn::Convert(from, to),
        };
        built_in(function, &[value])
    }

    /// Whether a number, without its fraction, is one of a type for whole numbers.
    fn fits(&mut self, from: Number, to: Integer, value: ExprId) -> Expr {
        let (low, high) = to.range();
        let bounds = match from {
            Number::Integer(own) => {
                let (own_low, own_high) = own.range();
                let low = (own_low < low).then_some(Bound {
                    operator: Comparison::GreaterOrEqual,
                    end: Literal::Integer(low, own),
                });
                let high = (own_high > high).then_some(Bound {
                    operator: Comparison::LessOrEqual,
                    end: Literal::Integer(high, own),
                });
                [low, high]
            }
            Number::Float(own) => {
                // As `f64`, the first number beyond an end is exact, but for -2^63 - 1. There is
                // no number between that one and the end.
                let below = if low < -(1 << 53) {
                    Bound::of_double(Comparison::GreaterOrEqual, low)
                } else {
                    Bound::of_double(Comparison::Greater, low - 1)
                };
                let above = Bound::of_double(Comparison::Less, high + 1);
                let double = self.converted(Number::Float(own), Number::Float(Float::F64), value);
                let value = self.body.expressions.alloc(double);
                return self.both(value, [Some(below), Some(above)]);
            }
        };
        self.both(value, bounds)
    }

    fn both(&mut self, value: ExprId, bounds: [Option<Bound>; 2]) -> Expr {
        let mut found: Option<Expr> = None;
        for bound in bounds.into_iter().flatten() {
            let compared = self.compared(value, bound);
            found = Some(match found {
                None => compared,
                Some(first) => self.and(first, compared),
            });
        }
        found.unwrap_or(Expr::Literal(Literal::Bool(true)))
    }

    fn compared(&mut self, value: ExprId, Bound { operator, end }: Bound) -> Expr {
        // Each expression is there once.
        let value = self.body.expressions[value].clone();
        let ty = if let Literal::Integer(_, integer) = &end {
            Ty::Integer(*integer)
        } else {
            Ty::Float(Float::F64)
        };
        Expr::Compare {
            operator,
            ty,
            left: self.body.expressions.alloc(value),
            right: self.body.expressions.alloc(Expr::Literal(end)),
        }
    }

    /// `first && second`
    fn and(&mut self, first: Expr, second: Expr) -> Expr {
        let no = Expr::Literal(Literal::Bool(false));
        let mut arm = |is: bool, value: Expr| Arm {
            pattern: (self.body.patterns).alloc(Pattern::Literal(Literal::Bool(is))),
            condition: None,
            value: self.body.expressions.alloc(value),
        };
        let arms = [arm(true, second), arm(false, no)];
        Expr::Match {
            value: self.body.expressions.alloc(first),
            arms: arms.into(),
        }
    }
}

/// An end of a type, and how a number that fits is compared with it.
struct Bound {
    operator: Comparison,
    end: Literal,
}

impl Bound {
    /// A whole number that is an `f64`.
    fn of_double(operator: Comparison, end: i128) -> Self {
        Self {
            operator,
            end: Literal::Float(format!("{end}.0"), Float::F64),
        }
    }
}

fn built_in(function: BuiltIn, arguments: &[ExprId]) -> Expr {
    Expr::BuiltIn {
        function,
        arguments: arguments.into(),
        effects: Effects::none(),
    }
}

/// Whether each number of a type is one of a type for whole numbers.
fn always_fits(from: Number, to: Integer) -> bool {
    let Number::Integer(from) = from else {
        return false;
    };
    let ((low, high), (to_low, to_high)) = (from.range(), to.range());
    to_low <= low && high <= to_high
}

fn smallest(own: Number) -> Literal {
    match own {
        Number::Integer(own) => Literal::Integer(own.range().0, own),
        Number::Float(own) => Literal::Float(format!("-{}", largest_float(own)), own),
    }
}

fn largest(own: Number) -> Literal {
    match own {
        Number::Integer(own) => Literal::Integer(own.range().1, own),
        Number::Float(own) => Literal::Float(largest_float(own), own),
    }
}

fn largest_float(own: Float) -> String {
    let largest = match own {
        Float::F32 => f64::from(f32::MAX),
        Float::F64 => f64::MAX,
    };
    format!("{largest:?}")
}
