//! Finds values that a `match` forgets, and arms that are never used (EXP-15).

use asterion_diag::Report;
use asterion_resolve::{Literal, Pattern, PatternId, Primitive, Sign, TypeDefinition};
use asterion_span::{NodeId, Symbol, UnorderedMap};
use asterion_spec::SpecRule;

use crate::checked::{Checked, Creator};
use crate::checker::Checker;
use crate::context::Context;
use crate::matches::usefulness::{Counts, Coverage, Findings, Head, Shape};
use crate::types::ty::{Ty, TyId};

/// Patterns that are compared with a value, one after the other.
pub(crate) struct Choice {
    pub(crate) kind: ChoiceKind,
    pub(crate) options: Vec<Candidate>,
    /// The type of the value.
    pub(crate) ty: TyId,
    pub(crate) node: NodeId,
}

/// One of the patterns of a [`Choice`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Candidate {
    pub(crate) pattern: PatternId,
    pub(crate) node: NodeId,
    pub(crate) counts: Counts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChoiceKind {
    Match,
    IfLet,
    /// `let`, and the parameters of closures.
    Let,
}

impl Checker<'_, '_> {
    pub(crate) fn check_choices(&mut self, checked: &mut Checked) {
        for choice in std::mem::take(&mut self.choices) {
            let mut done = UnorderedMap::default();
            let types = &mut checked.types;
            let ty = self.finish_type(choice.ty, types, &mut done, choice.node);
            // Values that were not understood, or that never exist, need no patterns.
            if let Ty::Error(_) | Ty::Primitive(Primitive::Never) = checked.types.get(ty) {
                continue;
            }
            let shapes = choice.options.iter().map(|candidate| {
                let shape = self.shape(candidate.pattern, checked)?;
                Some((shape, candidate.counts))
            });
            let shapes: Option<Vec<_>> = shapes.collect();
            // Mistakes in the patterns have already been reported.
            let Some(shapes) = shapes else { continue };
            let mut coverage = Coverage {
                context: self.context,
                item: self.item,
                types: &mut checked.types,
                steps: 0,
            };
            let Ok(findings) = coverage.examine(&shapes, ty) else {
                let message = "these patterns are too complex to check";
                let place = self.place(choice.node);
                self.report(Report::new(SpecRule::ARC_20, place, message));
                continue;
            };
            let reports = self.describe(&choice, &findings);
            for report in reports.warnings {
                self.diagnostics.warning(report);
            }
            if let Some(error) = reports.error {
                self.report(error);
            }
        }
    }

    /// Returns `None` if there is an error in the pattern.
    fn shape(&self, id: PatternId, checked: &Checked) -> Option<Shape> {
        let all = |parts: &[PatternId]| -> Option<Vec<Shape>> {
            parts
                .iter()
                .map(|part| self.shape(*part, checked))
                .collect()
        };
        let ty = checked.types.get(*checked.patterns.get(&id)?);
        if let Ty::Error(_) = ty {
            return None;
        }
        Some(match &self.body.patterns[id].content {
            Pattern::Error(_) => return None,
            Pattern::Wildcard | Pattern::Variable(_, None) => Shape::Any,
            Pattern::Variable(_, Some(inner)) => self.shape(*inner, checked)?,
            Pattern::Literal(sign, literal) => Shape::One(head(*sign, *literal), Vec::new()),
            Pattern::Tuple(parts) if parts.is_empty() => Shape::Any,
            Pattern::Tuple(parts) => Shape::One(Head::Tuple, all(parts)?),
            Pattern::Or(alternatives) => Shape::Or(all(alternatives)?),
            Pattern::Constructor { payload, .. } => {
                let creator = checked.expected.get(&id)?;
                let parts = payload.as_deref().unwrap_or_default();
                Shape::One(Head::Creator(*creator), all(parts)?)
            }
            Pattern::Record { fields, .. } => {
                let &Ty::Named(item, _) = ty else { return None };
                let variant = None;
                let creator = checked.expected.get(&id).copied();
                let creator = creator.unwrap_or(Creator { item, variant });
                let names = field_names(creator, self.context)?;
                let parts = names.iter().map(|name| {
                    let field = fields.iter().find(|field| field.name == *name);
                    field.map_or(Some(Shape::Any), |field| self.shape(field.pattern, checked))
                });
                Shape::One(Head::Creator(creator), parts.collect::<Option<_>>()?)
            }
        })
    }

    fn describe(&self, choice: &Choice, findings: &Findings) -> Reports {
        let Findings { unused, forgotten } = findings;
        let mut warnings = Vec::new();
        let unused = unused.iter().filter_map(|index| choice.options.get(*index));
        for Candidate { node, .. } in unused {
            let message = "this arm is never used, because the arms before it cover it";
            warnings.push(Report::new(SpecRule::EXP_15, self.place(*node), message));
        }
        let place = self.place(choice.node);
        let error = match choice.kind {
            ChoiceKind::IfLet if forgotten.is_empty() => {
                let message = "this pattern always fits; write `let` instead of `if let`";
                warnings.push(Report::new(SpecRule::EXP_15, place, message));
                None
            }
            ChoiceKind::IfLet => None,
            ChoiceKind::Match | ChoiceKind::Let if forgotten.is_empty() => None,
            ChoiceKind::Match | ChoiceKind::Let => {
                let examples = forgotten.iter();
                let examples = examples.map(|shape| format!("`{}`", self.example(shape)));
                let examples = examples.collect::<Vec<_>>().join(", ");
                Some(
                    if choice.kind == ChoiceKind::Match && forgotten.contains(&Shape::Any) {
                        let message = "this `match` does not cover all values";
                        Report::new(SpecRule::EXP_15, place, message)
                            .note("add an arm for the rest, as in `_ => ...`")
                    } else if choice.kind == ChoiceKind::Match {
                        let message = format!("this `match` does not cover {examples}");
                        Report::new(SpecRule::EXP_15, place, message)
                    } else {
                        let message = format!("this pattern does not fit {examples}");
                        let note = "use `match`, or `if let ... { } else { }`";
                        Report::new(SpecRule::EXP_04, place, message).note(note)
                    },
                )
            }
        };
        Reports { warnings, error }
    }

    /// Writes a forgotten value as a pattern.
    fn example(&self, shape: &Shape) -> String {
        let (head, parts) = match shape {
            Shape::Any => return "_".to_owned(),
            Shape::Or(alternatives) => {
                let texts = alternatives.iter().map(|shape| self.example(shape));
                return texts.collect::<Vec<_>>().join(" | ");
            }
            Shape::One(head, parts) => (head, parts),
        };
        let all = || {
            let texts = parts.iter().map(|shape| self.example(shape));
            texts.collect::<Vec<_>>()
        };
        match head {
            Head::Tuple => format!("({})", all().join(", ")),
            Head::Bool(value) => value.to_string(),
            Head::Integer(value) => value.to_string(),
            Head::Char(value) => format!("'{}'", value.escape_default()),
            Head::Float(digits, is_negative) => {
                let sign = if *is_negative { "-" } else { "" };
                format!("{sign}{}", self.text(*digits))
            }
            Head::Text(text) => format!("\"{}\"", self.text(*text).escape_default()),
            Head::Creator(creator) => {
                let name = self.text(creator.variant.unwrap_or(creator.item.name));
                let Some(names) = field_names(*creator, self.context) else {
                    return if parts.is_empty() {
                        name
                    } else {
                        format!("{name}({})", all().join(", "))
                    };
                };
                let mut fields = Vec::new();
                for (field, shape) in names.iter().zip(parts) {
                    if *shape != Shape::Any {
                        let field = self.text(*field);
                        fields.push(format!("{field}: {}", self.example(shape)));
                    }
                }
                if fields.len() < parts.len() {
                    fields.push("..".to_owned());
                }
                format!("{name} {{ {} }}", fields.join(", "))
            }
        }
    }
}

struct Reports {
    warnings: Vec<Report>,
    error: Option<Report>,
}

fn head(sign: Sign, literal: Literal) -> Head {
    let is_negative = sign == Sign::Minus;
    match literal {
        Literal::Bool(value) => Head::Bool(value),
        Literal::Char(value) => Head::Char(value),
        Literal::String(text) => Head::Text(text),
        Literal::Float { digits, .. } => Head::Float(digits, is_negative),
        Literal::Integer { value, .. } => {
            let value = i128::from(value);
            Head::Integer(if is_negative { -value } else { value })
        }
    }
}

/// The names of the fields that `creator` sets, if they have names.
fn field_names(creator: Creator, context: Context<'_>) -> Option<Vec<Symbol>> {
    let fields = match (context.declared(creator.item)?.definition, creator.variant) {
        (TypeDefinition::Record(fields), None) => fields,
        (TypeDefinition::Sum(variants), Some(name)) => {
            let variant = variants.iter().find(|variant| variant.name == name)?;
            let asterion_resolve::Payload::Labeled(fields) = &variant.payload else {
                return None;
            };
            fields
        }
        _ => return None,
    };
    Some(fields.iter().map(|field| field.name).collect())
}
