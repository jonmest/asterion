//! A group written directly as the value of `match`, or of a `let` with a group pattern. It is
//! taken apart at once and never built, so its parts may be `local` (MODE-05).

use asterion_resolve::{Expr, ExprId, Pattern, PatternId};

use crate::modes::values::{Limit, Problem, Use, Values};

/// What a pattern is matched against.
pub(super) enum Matched {
    /// A value, and its limit if it is `local`.
    Whole(Option<Limit>),
    /// The parts of a group that is not built, and their limits.
    Parts(Vec<Option<Limit>>),
}

impl Values<'_> {
    /// The value of `match`. A group is matched part by part.
    pub(super) fn matched(&mut self, value: ExprId) -> Matched {
        let body = self.body;
        let Expr::Tuple(parts) = &body.expressions[value].content else {
            return Matched::Whole(self.value(value));
        };
        Matched::Parts(parts.iter().map(|part| self.value(*part)).collect())
    }

    /// The value of `let`. A group is matched part by part only if the pattern is a group too.
    pub(super) fn matched_by_let(&mut self, pattern: PatternId, value: ExprId) -> Matched {
        if matches!(self.body.patterns[pattern].content, Pattern::Tuple(_)) {
            self.matched(value)
        } else {
            Matched::Whole(self.value(value))
        }
    }

    /// Declares the variables of a pattern. A part that is reported as built is reported once.
    pub(super) fn bind_matched(&mut self, pattern: PatternId, matched: &mut Matched) {
        match matched {
            Matched::Whole(limit) => self.bind(pattern, *limit),
            Matched::Parts(parts) => {
                if self.bind_parts(pattern, parts) {
                    *matched = Matched::Parts(vec![None; parts.len()]);
                }
            }
        }
    }

    /// Declares the variables of a pattern for the parts of a group, each with the limit of its
    /// part. A pattern that takes the group as a whole would build it, which a `local` part cannot
    /// be put into. Returns whether it did.
    fn bind_parts(&mut self, pattern: PatternId, parts: &[Option<Limit>]) -> bool {
        let body = self.body;
        match &body.patterns[pattern].content {
            Pattern::Tuple(patterns) if patterns.len() == parts.len() => {
                for (pattern, limit) in patterns.iter().zip(parts) {
                    self.bind(*pattern, *limit);
                }
                false
            }
            Pattern::Or(alternatives) => {
                let was_alternative = self.is_alternative;
                let mut is_built = false;
                for alternative in alternatives {
                    is_built |= self.bind_parts(*alternative, parts);
                    self.is_alternative = true;
                }
                self.is_alternative = was_alternative;
                is_built
            }
            Pattern::Error(_) | Pattern::Wildcard | Pattern::Literal(..) => false,
            Pattern::Variable(..)
            | Pattern::Constructor { .. }
            | Pattern::Record { .. }
            | Pattern::Tuple(_)
            | Pattern::List { .. }
            | Pattern::Text(_) => {
                let limits: Vec<Limit> = parts.iter().flatten().copied().collect();
                for limit in &limits {
                    let how = Use::Stored;
                    self.problems.push(Problem { limit: *limit, how });
                }
                self.bind(pattern, None);
                !limits.is_empty()
            }
        }
    }
}
