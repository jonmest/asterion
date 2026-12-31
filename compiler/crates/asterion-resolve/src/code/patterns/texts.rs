//! Texts with values in patterns, such as `path"/orders/${id}"` (EXP-68).

use asterion_span::NodeId;
use asterion_syntax::ast;

use crate::code::body::BodyLowering;
use crate::code::literals::{OtherEscapes, Piece};
use crate::code::pattern_tree::{Pattern, Shadowed, Sign, TextPattern};
use crate::code::patterns::steps::{self, Step};
use crate::code::patterns::variables::Variables;
use crate::code::tree::{Literal, PatternId};

/// What is in a `${ }` of a pattern.
#[derive(Debug, Clone, Copy)]
enum Inside {
    /// A name or `_`, for one step.
    One(PatternId),
    /// `..`, for all steps that are left.
    Rest(PatternId),
}

impl Inside {
    fn pattern(self) -> PatternId {
        let (Self::One(pattern) | Self::Rest(pattern)) = self;
        pattern
    }
}

impl BodyLowering<'_> {
    pub(super) fn text_pattern(
        &mut self,
        pattern: &ast::TextPat,
        node: NodeId,
        variables: &mut Variables,
    ) -> Pattern {
        let Some(text) = pattern.text() else {
            return Pattern::Error(self.base.missing(node));
        };
        let tag = pattern.tag().map(|tag| self.tag(tag));
        let mut shadowed = Vec::new();
        let pieces = self.pieces(&text, OtherEscapes::Kept, |this, interpolation| {
            if let Some(rest) = interpolation.rest() {
                return Inside::Rest(this.rest_pattern(&rest, variables));
            }
            if let Some(ast::Pattern::BindPat(bind)) = interpolation.pattern()
                && let Some(name) = bind.name()
                && let Some(before) = this.visible_local(this.base.symbol(&name))
            {
                let node = this.base.node(name);
                shadowed.push(Shadowed { node, before });
            }
            let node = this.node(interpolation);
            let inside = interpolation.pattern();
            Inside::One(this.optional_pattern(inside.as_ref(), node, variables))
        });

        let mut fragments = vec![String::new()];
        let mut values = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Fixed(text) => {
                    if let Some(last) = fragments.last_mut() {
                        last.push_str(&text);
                    }
                }
                Piece::Value(value) => {
                    values.push(value);
                    fragments.push(String::new());
                }
            }
        }

        let (elements, rest) = self.elements_of(&fragments, &values, node);
        let elements = elements.into();
        let steps = self.add_pattern(Pattern::List { elements, rest }, node);
        let rest = values
            .iter()
            .position(|value| matches!(value, Inside::Rest(_)));
        let fragments = fragments.iter().map(|text| self.base.text_symbol(text));
        Pattern::Text(TextPattern {
            tag,
            fragments: fragments.collect(),
            values: values.iter().map(|value| value.pattern()).collect(),
            rest,
            shadowed: shadowed.into(),
            steps,
        })
    }

    /// The patterns of the steps, or all patterns in the text if it writes no steps, which the checker reports.
    fn elements_of(
        &mut self,
        fragments: &[String],
        values: &[Inside],
        node: NodeId,
    ) -> (Vec<PatternId>, Option<PatternId>) {
        let Ok(steps) = steps::steps_of(fragments) else {
            return (values.iter().map(|value| value.pattern()).collect(), None);
        };
        let mut elements = Vec::new();
        let mut rest = None;
        for step in steps {
            match step {
                Step::Fixed(text) => {
                    let text = Literal::String(self.base.text_symbol(&text));
                    elements.push(self.add_pattern(Pattern::Literal(Sign::Plus, text), node));
                }
                Step::Value(index) => match values.get(index) {
                    Some(Inside::Rest(pattern)) if rest.is_none() => rest = Some(*pattern),
                    Some(value) => elements.push(value.pattern()),
                    None => {}
                },
            }
        }
        (elements, rest)
    }
}
