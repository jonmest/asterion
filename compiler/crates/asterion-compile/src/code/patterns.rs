//! Patterns.

use asterion_core::{FieldPattern, Length, Literal, Pattern};
use asterion_diag::ErrorReported;
use asterion_resolve::{PatternId, Sign, TypeDefinition};
use asterion_span::{NodeId, Symbol};

use crate::code::data;
use crate::code::expressions;
use crate::code::lowering::Lowering;

impl Lowering<'_, '_> {
    /// Turns a pattern into Core, and declares its variables.
    pub(crate) fn pattern(
        &mut self,
        id: PatternId,
    ) -> Result<asterion_core::PatternId, ErrorReported> {
        let body = self.code.body;
        let node = body.patterns[id].node;
        let pattern = match &body.patterns[id].content {
            asterion_resolve::Pattern::Error(error) => return Err(*error),
            asterion_resolve::Pattern::Wildcard => Pattern::Any,
            asterion_resolve::Pattern::Literal(sign, literal) => {
                Pattern::Literal(self.literal_pattern(id, *sign, *literal)?)
            }
            asterion_resolve::Pattern::Variable(local, inner) => {
                // The alternatives of an or-pattern share their variables.
                let variable = match self.find(*local) {
                    Some(variable) => variable,
                    None => self.declare(*local)?,
                };
                let inner = inner.map(|inner| self.pattern(inner)).transpose()?;
                Pattern::Variable(variable, inner)
            }
            asterion_resolve::Pattern::Constructor { payload, .. } => {
                let payload = payload.as_deref().unwrap_or_default();
                self.constructor_pattern(id, payload, node)?
            }
            asterion_resolve::Pattern::Record { fields, .. } => {
                let creator = self.code.checked.expected.get(&id);
                let variant = creator.and_then(|creator| creator.variant);
                let mut patterns = Vec::new();
                for field in fields {
                    patterns.push(FieldPattern {
                        name: self.code.project.text(field.name),
                        pattern: self.pattern(field.pattern)?,
                    });
                }
                Pattern::Fields {
                    variant: variant.map(|name| self.code.project.text(name)),
                    fields: patterns.into(),
                }
            }
            asterion_resolve::Pattern::Tuple(parts) if parts.is_empty() => {
                Pattern::Literal(Literal::Unit)
            }
            asterion_resolve::Pattern::Tuple(parts) => Pattern::Tuple(self.patterns_of(parts)?),
            asterion_resolve::Pattern::List { elements, rest } => {
                return self.list_pattern(id, elements, *rest);
            }
            asterion_resolve::Pattern::Text(text) => {
                self.constructor_pattern(id, &[text.steps], node)?
            }
            asterion_resolve::Pattern::Or(alternatives) => {
                Pattern::Or(self.patterns_of(alternatives)?)
            }
        };
        Ok(self.patterns.alloc(pattern))
    }

    fn patterns_of(
        &mut self,
        ids: &[PatternId],
    ) -> Result<Box<[asterion_core::PatternId]>, ErrorReported> {
        ids.iter().map(|id| self.pattern(*id)).collect()
    }

    /// For a list, `[a, ..rest]` becomes `Link(a, rest)`, and `[a]` becomes `Link(a, Empty)`.
    fn list_pattern(
        &mut self,
        id: PatternId,
        elements: &[PatternId],
        rest: Option<PatternId>,
    ) -> Result<asterion_core::PatternId, ErrorReported> {
        let node = self.code.body.patterns[id].node;
        let ty = self.code.checked.patterns.get(&id).copied();
        let ty = self.ty(ty, node)?;
        if let asterion_core::Ty::Array(_) = ty {
            let elements = self.patterns_of(elements)?;
            let length = rest.map_or(Length::Same, |_| Length::SameOrMore);
            let rest = rest.map(|rest| self.pattern(rest)).transpose()?;
            let rest = rest.filter(|rest| !matches!(self.patterns[*rest], Pattern::Any));
            return Ok(self.patterns.alloc(Pattern::Array {
                elements,
                length,
                rest,
            }));
        }
        let definition = if let asterion_core::Ty::Named { id, .. } = ty {
            self.code.definition(id)
        } else {
            None
        };
        let Some(TypeDefinition::Sum(variants)) = definition else {
            return Err(self.broken(node, "this is not a list"));
        };
        let [empty, link] = &variants[..] else {
            return Err(self.broken(node, "a list has two variants"));
        };
        let elements = self.patterns_of(elements)?;
        let mut pattern = if let Some(rest) = rest {
            self.pattern(rest)?
        } else {
            let empty = self.variant_pattern(empty.name, &[]);
            self.patterns.alloc(empty)
        };
        for element in elements.iter().rev() {
            let link = self.variant_pattern(link.name, &[*element, pattern]);
            pattern = self.patterns.alloc(link);
        }
        Ok(pattern)
    }

    /// A variant whose fields have no names.
    fn variant_pattern(&self, name: Symbol, parts: &[asterion_core::PatternId]) -> Pattern {
        let fields = parts.iter().enumerate();
        let fields = fields.map(|(position, pattern)| FieldPattern {
            name: data::field_name(position),
            pattern: *pattern,
        });
        Pattern::Fields {
            variant: Some(self.code.project.text(name)),
            fields: fields.collect(),
        }
    }

    fn literal_pattern(
        &mut self,
        id: PatternId,
        sign: Sign,
        literal: asterion_resolve::Literal,
    ) -> Result<Literal, ErrorReported> {
        let ty = self.code.checked.patterns.get(&id).copied();
        let node = self.code.body.patterns[id].node;
        let literal = self.literal(literal, ty, node)?;
        Ok(match (sign, literal) {
            (Sign::Minus, literal) => expressions::negative(literal),
            (Sign::Plus, literal) => literal,
        })
    }

    /// `Some(x)`, or `Email(text)` for an `opaque` type that wraps another.
    fn constructor_pattern(
        &mut self,
        id: PatternId,
        payload: &[PatternId],
        node: NodeId,
    ) -> Result<Pattern, ErrorReported> {
        let creator = self.code.checked.expected.get(&id).copied();
        let creator = creator.ok_or_else(|| self.broken(node, "a pattern was not checked"))?;
        let patterns = self.patterns_of(payload)?;
        if let Some(name) = creator.variant {
            return Ok(self.variant_pattern(name, &patterns));
        }
        match patterns[..] {
            [inner] => Ok(Pattern::Wrapped(inner)),
            _ => Err(self.broken(node, "an `opaque` type wraps one value")),
        }
    }
}
