//! Values from outside in the variables of patterns, and patterns that compare (TYP-65).

use asterion_resolve::{ExprId, Literal, Pattern, PatternId};

use crate::warnings::outside::taint::{Step, Taint};
use crate::warnings::outside::walk::{self, Walk};

impl Walk<'_, '_> {
    /// Gives the variables of `pattern` the parts of `taint` that they take.
    pub(crate) fn bind(&mut self, pattern: PatternId, taint: &Taint) {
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
                    let part = self.origins.take(taint, walk::element_step(position));
                    self.bind(*inner, &part);
                }
            }
            Pattern::List { elements, rest } => {
                let item = self.origins.take(taint, Step::Item);
                for inner in elements {
                    self.bind(*inner, &item);
                }
                if let Some(rest) = rest {
                    self.bind(*rest, taint);
                }
            }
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

    /// `if let` and `while let`: a pattern with a number or a text in it compares the value.
    pub(crate) fn compared(&mut self, pattern: PatternId, value: ExprId) {
        let taint = self.expr(value);
        if self.has_literal(pattern) {
            self.origins.look(&taint);
        }
        self.bind(pattern, &taint);
    }

    /// Whether a pattern has a number, a character, or a text in it.
    pub(crate) fn has_literal(&self, pattern: PatternId) -> bool {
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
            Pattern::Wildcard | Pattern::Error(_) => false,
        }
    }
}
