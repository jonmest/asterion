//! A `Result` in a `Result`, as a call gives that can fail and whose value is a `Result` too, compared with
//! the patterns of the inner one: a forgotten `?` as well (EFF-19).

use asterion_resolve::{Constructor, Pattern, PatternId};
use asterion_span::Symbol;

use crate::checker::Checker;
use crate::types::ty::TyId;

impl Checker<'_, '_> {
    /// Whether one of the patterns is an `Err(...)` of a variant that only the inner `Result` can have. `ok` and
    /// `error` are the parts of the outer one.
    pub(super) fn are_for_inner(&self, patterns: &[PatternId], ok: TyId, error: TyId) -> bool {
        let Some((_, inner)) = self.parts_of_result(ok) else {
            return false;
        };
        let is_inner = |name: Symbol| {
            self.owner_of_variant(inner, name).is_some()
                && self.owner_of_variant(error, name).is_none()
        };
        let mut patterns = patterns.iter();
        patterns.any(|pattern| self.has_failure(*pattern, &is_inner))
    }

    /// Whether a pattern is an `Err(...)` with a variant that `is_meant`.
    fn has_failure(&self, pattern: PatternId, is_meant: &dyn Fn(Symbol) -> bool) -> bool {
        match &self.body.patterns[pattern].content {
            Pattern::Or(patterns) => {
                let mut patterns = patterns.iter();
                patterns.any(|pattern| self.has_failure(*pattern, is_meant))
            }
            Pattern::Constructor {
                constructor: Constructor::Unqualified { name, .. },
                payload: Some(parts),
            } if self.text(*name) == "Err" => {
                let mut parts = parts.iter();
                parts.any(|part| self.has_variant(*part, is_meant))
            }
            Pattern::Error(_)
            | Pattern::Wildcard
            | Pattern::Literal(..)
            | Pattern::Variable(..)
            | Pattern::Constructor { .. }
            | Pattern::Record { .. }
            | Pattern::Tuple(_)
            | Pattern::List { .. }
            | Pattern::Text(_) => false,
        }
    }

    fn has_variant(&self, pattern: PatternId, is_meant: &dyn Fn(Symbol) -> bool) -> bool {
        match &self.body.patterns[pattern].content {
            Pattern::Or(patterns) => {
                let mut patterns = patterns.iter();
                patterns.any(|pattern| self.has_variant(*pattern, is_meant))
            }
            Pattern::Constructor { constructor, .. }
            | Pattern::Record {
                constructor: Some(constructor),
                ..
            } => match constructor {
                Constructor::Variant { name, .. } | Constructor::Unqualified { name, .. } => {
                    is_meant(*name)
                }
                Constructor::Type(_) | Constructor::Own(_) => false,
            },
            Pattern::Error(_)
            | Pattern::Wildcard
            | Pattern::Literal(..)
            | Pattern::Variable(..)
            | Pattern::Record { .. }
            | Pattern::Tuple(_)
            | Pattern::List { .. }
            | Pattern::Text(_) => false,
        }
    }
}
