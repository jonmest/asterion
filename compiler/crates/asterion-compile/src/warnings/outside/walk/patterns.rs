//! Values from outside in the variables of patterns, and what a pattern says about the value that it is
//! compared with (TYP-65).

use asterion_resolve::{Constructor, Literal, Pattern, PatternId, Sign};

use crate::warnings::outside::possible::{Condition, Known, Numbers};
use crate::warnings::outside::taint::{Step, Taint};
use crate::warnings::outside::walk::follow::{self, Walk};

impl Walk<'_, '_> {
    /// Gives the variables of `pattern` the parts of `taint` that they take.
    pub(super) fn bind(&mut self, pattern: PatternId, taint: &Taint) {
        let body = self.code.body;
        match &body.patterns[pattern].content {
            Pattern::Variable(local, inner) => {
                self.locals.insert(*local, taint.clone());
                if let Some(inner) = inner {
                    self.bind(*inner, taint);
                }
            }
            Pattern::Constructor {
                payload: Some(payload),
                ..
            } => {
                let whole = taint.whole();
                for inner in payload {
                    self.bind(*inner, &whole);
                }
            }
            Pattern::Record { fields, .. } => {
                for field in fields {
                    let part = self.origins.take(taint, Step::Field(field.name));
                    self.bind(field.pattern, &part);
                }
            }
            Pattern::Tuple(elements) => {
                for (position, inner) in elements.iter().enumerate() {
                    let part = self.origins.take(taint, follow::element_step(position));
                    self.bind(*inner, &part);
                }
            }
            Pattern::List { elements, rest } => {
                let item = self.origins.take(taint, Step::Item);
                for inner in elements {
                    self.bind(*inner, &item);
                }
                if let Some(rest) = rest {
                    self.bind(*rest, &taint.whole());
                }
            }
            Pattern::Text(text) => self.bind(text.steps, &taint.whole()),
            Pattern::Or(alternatives) => {
                for inner in alternatives {
                    self.bind(*inner, taint);
                }
            }
            Pattern::Constructor { payload: None, .. }
            | Pattern::Wildcard
            | Pattern::Literal(..)
            | Pattern::Error(_) => {}
        }
    }

    /// What is known where a value has the form of a pattern, and where it has not. A pattern with a
    /// number or a text in it compares the value.
    pub(super) fn compared(&mut self, pattern: PatternId, value: &Taint) -> Condition {
        if self.has_literal(pattern) {
            self.origins.look(value);
        }
        self.fits(pattern, value)
    }

    fn fits(&mut self, pattern: PatternId, value: &Taint) -> Condition {
        let body = self.code.body;
        match &body.patterns[pattern].content {
            Pattern::Wildcard | Pattern::Variable(_, None) => Condition::always(),
            Pattern::Variable(_, Some(inner)) => self.fits(*inner, value),
            Pattern::Literal(sign, literal) => self.is_literal(pattern, *sign, literal, value),
            Pattern::Constructor {
                constructor,
                payload,
            } => {
                let known = value.known();
                let condition = match self.name_of(constructor).as_str() {
                    "Ok" | "Some" => known,
                    "Err" | "None" => known.flipped(),
                    _ => Condition::default(),
                };
                let whole = value.whole();
                let inner = payload.iter().flatten();
                inner.fold(condition, |condition, inner| {
                    condition.with(&self.fits(*inner, &whole))
                })
            }
            Pattern::Record {
                constructor,
                fields,
                ..
            } => {
                let start = match constructor {
                    Some(_) => Condition::default(),
                    None => Condition::always(),
                };
                fields.iter().fold(start, |condition, field| {
                    let part = self.origins.take(value, Step::Field(field.name));
                    condition.with(&self.fits(field.pattern, &part))
                })
            }
            Pattern::Tuple(elements) => {
                let start = Condition::always();
                let elements = elements.iter().enumerate();
                elements.fold(start, |condition, (position, inner)| {
                    let part = self.origins.take(value, follow::element_step(position));
                    condition.with(&self.fits(*inner, &part))
                })
            }
            Pattern::List { elements, .. } => {
                let item = self.origins.take(value, Step::Item);
                elements
                    .iter()
                    .fold(Condition::default(), |condition, inner| {
                        condition.with(&self.fits(*inner, &item))
                    })
            }
            Pattern::Text(text) => self.fits(text.steps, value),
            Pattern::Or(alternatives) => self.one_fits(alternatives, value),
            Pattern::Error(_) => Condition::default(),
        }
    }

    /// What is known if one of some patterns fits.
    fn one_fits(&mut self, alternatives: &[PatternId], value: &Taint) -> Condition {
        let none = Condition::always().flipped();
        alternatives.iter().fold(none, |condition, inner| {
            let other = self.fits(*inner, value).flipped();
            condition.flipped().with(&other).flipped()
        })
    }

    fn is_literal(
        &mut self,
        pattern: PatternId,
        sign: Sign,
        literal: &Literal,
        value: &Taint,
    ) -> Condition {
        match literal {
            Literal::Bool(true) => value.known(),
            Literal::Bool(false) => value.known().flipped(),
            Literal::Integer { value: number, .. } => {
                let value = if value.is_clean() || !value.numbers.is_empty() {
                    value.clone()
                } else {
                    let of_type = self.numbers_of_pattern(pattern);
                    self.with_number(value.clone(), of_type.unwrap_or_else(Numbers::all))
                };
                let number = i128::from(*number);
                let number = match sign {
                    Sign::Plus => number,
                    Sign::Minus => 0_i128.saturating_sub(number),
                };
                let id = self.number_of(&value);
                let yes = Known::numbers(Numbers::one(number));
                let no = Known::numbers(Numbers::all().without(number));
                self.known_if(id, &yes, &no)
            }
            Literal::Float { .. } | Literal::Char(_) | Literal::String(_) => Condition::default(),
        }
    }

    /// What is known about a value that this constructor made.
    pub(super) fn created(&self, constructor: &Constructor) -> Condition {
        match self.name_of(constructor).as_str() {
            "Ok" | "Some" => Condition::always(),
            "Err" | "None" => Condition::always().flipped(),
            _ => Condition::default(),
        }
    }

    fn name_of(&self, constructor: &Constructor) -> String {
        let name = match constructor {
            Constructor::Variant { name, .. } | Constructor::Unqualified { name, .. } => {
                Some(*name)
            }
            Constructor::Own(name) => *name,
            Constructor::Type(_) => None,
        };
        let symbols = self.known.program.symbols;
        name.map(|name| symbols.text(name)).unwrap_or_default()
    }

    /// Whether a pattern has a number, a character, or a text in it.
    fn has_literal(&self, pattern: PatternId) -> bool {
        let body = self.code.body;
        match &body.patterns[pattern].content {
            Pattern::Literal(_, literal) => !matches!(literal, Literal::Bool(_)),
            Pattern::Variable(_, inner) => inner.is_some_and(|inner| self.has_literal(inner)),
            Pattern::Constructor { payload, .. } => payload
                .iter()
                .flatten()
                .any(|inner| self.has_literal(*inner)),
            Pattern::Record { fields, .. } => {
                fields.iter().any(|field| self.has_literal(field.pattern))
            }
            Pattern::Tuple(inner) | Pattern::Or(inner) => {
                inner.iter().any(|inner| self.has_literal(*inner))
            }
            Pattern::List { elements, rest } => elements
                .iter()
                .chain(rest)
                .any(|inner| self.has_literal(*inner)),
            Pattern::Text(text) => self.has_literal(text.steps),
            Pattern::Wildcard | Pattern::Error(_) => false,
        }
    }
}
