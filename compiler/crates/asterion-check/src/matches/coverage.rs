//! Finds values that a `match` forgets, and arms that are never used (EXP-15).

use std::mem;

use asterion_diag::{Edit, Fix, Location, Report};
use asterion_resolve::{Literal, Pattern, PatternId, Payload, Primitive, Sign, TypeDefinition};
use asterion_span::{NodeId, Symbol, UnorderedMap};
use asterion_spec::SpecRule;

use crate::checked::{Checked, Creator};
use crate::checker::Checker;
use crate::context::Context;
use crate::matches::usefulness::{Counts, Coverage, EXAMPLES, Findings, Head, Shape};
use crate::types::limits::MATCH_DEPTH;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Unifier;

/// The most fields of a variant that an arm gives a name to.
const FIELDS: usize = 4;

/// Why it is not known what a pattern fits.
enum NoShape {
    /// There is an error in the pattern.
    Mistake,
    /// Too many patterns are inside of each other (ARC-20).
    TooDeep,
}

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
    WhileLet,
    /// `let` without `else`.
    Let,
    /// `let` with `else`.
    LetElse,
    /// Parameters, and the pattern of a `for`.
    Parameter,
}

impl Checker<'_, '_> {
    pub(crate) fn check_choices(&mut self, checked: &mut Checked) {
        for choice in mem::take(&mut self.choices) {
            let mut done = UnorderedMap::default();
            let types = &mut checked.types;
            let ty = self.finish_type(choice.ty, types, &mut done, choice.node);
            // Values that were not understood, or that never exist, need no patterns.
            if let Ty::Error(_) | Ty::Primitive(Primitive::Never) = checked.types.get(ty) {
                continue;
            }
            let shapes = choice.options.iter().map(|candidate| {
                let shape = self.shape(candidate.pattern, checked, 0)?;
                Ok((shape, candidate.counts))
            });
            let shapes: Result<Vec<_>, _> = shapes.collect();
            // Other mistakes in the patterns have already been reported.
            if let Err(NoShape::Mistake) = shapes {
                continue;
            }
            let mut unifier = Unifier::default();
            unifier.types = mem::take(&mut checked.types);
            let mut coverage = Coverage {
                context: self.context,
                item: self.item,
                signature: self.signature,
                unifier: &mut unifier,
                simplified: UnorderedMap::default(),
                steps: 0,
            };
            let findings = shapes.map(|shapes| coverage.examine(&shapes, ty));
            checked.types = unifier.types;
            let Ok(Ok(findings)) = findings else {
                let message = "these patterns are too complex to check; split this into several \
                               `match`";
                let place = self.place(choice.node);
                self.report(Report::new(SpecRule::ARC_20, place, message));
                continue;
            };
            let reports = self.describe(&choice, &findings);
            // After another mistake, the types can be others than the author meant.
            if self.error.is_none() {
                for report in reports.warnings {
                    self.diagnostics.warning(report);
                }
            }
            if let Some(error) = reports.error {
                self.report(error);
            }
        }
    }

    /// What a pattern fits, where `depth` other patterns are around it.
    fn shape(&self, id: PatternId, checked: &Checked, depth: usize) -> Result<Shape, NoShape> {
        if depth > MATCH_DEPTH {
            return Err(NoShape::TooDeep);
        }
        let one = |part: PatternId| self.shape(part, checked, depth + 1);
        let all = |parts: &[PatternId]| -> Result<Vec<Shape>, NoShape> {
            parts.iter().map(|part| one(*part)).collect()
        };
        let ty = checked.patterns.get(&id).ok_or(NoShape::Mistake)?;
        let ty = checked.types.get(*ty);
        if let Ty::Error(_) = ty {
            return Err(NoShape::Mistake);
        }
        Ok(match &self.body.patterns[id].content {
            Pattern::Error(_) => return Err(NoShape::Mistake),
            Pattern::Wildcard | Pattern::Variable(_, None) => Shape::Any,
            Pattern::Variable(_, Some(inner)) => one(*inner)?,
            Pattern::Literal(sign, literal) => Shape::One(head(*sign, *literal), Vec::new()),
            Pattern::Tuple(parts) if parts.is_empty() => Shape::Any,
            Pattern::Tuple(parts) => Shape::One(Head::Tuple, all(parts)?),
            Pattern::List { elements, rest } => {
                let inside = |(position, part): (usize, &PatternId)| {
                    // Each element is inside of the one before it.
                    self.shape(*part, checked, depth + 1 + position)
                };
                let elements = elements.iter().enumerate().map(inside);
                let elements: Vec<_> = elements.collect::<Result<_, _>>()?;
                let rest = rest.map(|rest| inside((elements.len(), &rest)));
                let shape = self.list_shape(elements, rest.transpose()?);
                shape.ok_or(NoShape::Mistake)?
            }
            Pattern::Or(alternatives) => Shape::Or(all(alternatives)?),
            Pattern::Text(text) => {
                let creator = checked.expected.get(&id).ok_or(NoShape::Mistake)?;
                Shape::One(Head::Creator(*creator), all(&[text.steps])?)
            }
            Pattern::Constructor { payload, .. } => {
                let creator = checked.expected.get(&id).ok_or(NoShape::Mistake)?;
                let parts = payload.as_deref().unwrap_or_default();
                Shape::One(Head::Creator(*creator), all(parts)?)
            }
            Pattern::Record { fields, .. } => {
                let &Ty::Named(item, _) = ty else {
                    return Err(NoShape::Mistake);
                };
                let variant = None;
                let creator = checked.expected.get(&id).copied();
                let creator = creator.unwrap_or(Creator { item, variant });
                let names = field_names(creator, self.context).ok_or(NoShape::Mistake)?;
                let parts = names.iter().map(|name| {
                    let field = fields.iter().find(|field| field.name == *name);
                    field.map_or(Ok(Shape::Any), |field| one(field.pattern))
                });
                Shape::One(Head::Creator(creator), parts.collect::<Result<_, _>>()?)
            }
        })
    }

    fn describe(&self, choice: &Choice, findings: &Findings) -> Reports {
        let Findings { unused, forgotten } = findings;
        let forgotten = &self.told(forgotten)[..];
        let mut warnings = Vec::new();
        let unused = unused.iter().filter_map(|index| choice.options.get(*index));
        let message = if choice.kind == ChoiceKind::Match {
            "this arm never runs, because the arms before it already cover its values"
        } else {
            "this pattern never matches"
        };
        for Candidate { node, .. } in unused {
            warnings.push(Report::new(SpecRule::EXP_15, self.place(*node), message));
        }
        let place = self.place(choice.node);
        let error = match choice.kind {
            ChoiceKind::IfLet if forgotten.is_empty() => {
                let message = "this pattern always matches, so write `let` instead of `if let`";
                warnings.push(Report::new(SpecRule::EXP_15, place, message));
                None
            }
            ChoiceKind::WhileLet if forgotten.is_empty() => {
                let message = "this pattern always matches, so the condition never ends this loop; \
                               write `while true`, and a `let` in its block";
                warnings.push(Report::new(SpecRule::EXP_15, place, message));
                None
            }
            ChoiceKind::LetElse if forgotten.is_empty() => {
                let message = "this pattern always matches, so leave out the `else`, which never \
                               runs";
                warnings.push(Report::new(SpecRule::EXP_53, place, message));
                None
            }
            ChoiceKind::IfLet | ChoiceKind::WhileLet | ChoiceKind::LetElse => None,
            ChoiceKind::Match | ChoiceKind::Let | ChoiceKind::Parameter if forgotten.is_empty() => {
                None
            }
            ChoiceKind::Match | ChoiceKind::Let | ChoiceKind::Parameter => {
                Some(self.not_covered(choice, forgotten))
            }
        };
        Reports { warnings, error }
    }

    /// The error for a choice that forgets values.
    fn not_covered(&self, choice: &Choice, forgotten: &[Shape]) -> Report {
        let place = self.place(choice.node);
        let examples = forgotten.iter().take(EXAMPLES);
        let examples = examples.map(|shape| format!("`{}`", self.example(shape)));
        let examples = examples.collect::<Vec<_>>().join(", ");
        let report = if choice.kind == ChoiceKind::Match && forgotten.contains(&Shape::Any) {
            let message = "this `match` does not cover all values";
            Report::new(SpecRule::EXP_15, place, message)
                .note("add an arm for the rest, as in `_ => ...`")
        } else if choice.kind == ChoiceKind::Match {
            let message = format!("this `match` does not cover {examples}");
            Report::new(SpecRule::EXP_15, place, message)
        } else {
            let message = if forgotten.contains(&Shape::Any) {
                "this pattern does not match every value".to_owned()
            } else {
                format!("this pattern does not match {examples}")
            };
            Report::new(SpecRule::EXP_04, place, message).note(instead(choice.kind))
        };
        let fix = (choice.kind == ChoiceKind::Match).then(|| self.arms_to_add(place, forgotten));
        fix.into_iter().fold(report, Report::fix)
    }

    /// Adds an arm for each forgotten value.
    fn arms_to_add(&self, place: Location, forgotten: &[Shape]) -> Fix {
        let arms = forgotten.iter().map(|shape| {
            let pattern = self
                .named_fields(shape)
                .unwrap_or_else(|| self.example(shape));
            format!("{pattern} => todo()")
        });
        let title = match forgotten {
            [Shape::Any] => "add an arm for the rest".to_owned(),
            [only] => format!("add an arm for `{}`", self.example(only)),
            _ => "add the missing arms".to_owned(),
        };
        let arms = arms.collect();
        Fix::new(
            title,
            Edit::Arms {
                location: place,
                arms,
            },
        )
    }

    /// `Square { side }` for a value whose fields can be anything: the arm most likely needs them.
    fn named_fields(&self, shape: &Shape) -> Option<String> {
        let Shape::One(Head::Creator(creator), parts) = shape else {
            return None;
        };
        let names = field_names(*creator, self.context)?;
        let is_any = parts.iter().all(|part| *part == Shape::Any);
        if !is_any || !(1..=FIELDS).contains(&names.len()) {
            return None;
        }
        let owner = self.text(creator.variant.unwrap_or(creator.item.name));
        let names: Vec<_> = names.iter().map(|name| self.text(*name)).collect();
        Some(format!("{owner} {{ {} }}", names.join(", ")))
    }

    /// The forgotten values that a message names, each once.
    fn told(&self, forgotten: &[Shape]) -> Vec<Shape> {
        let mut told: Vec<Shape> = Vec::new();
        let seen = forgotten.iter().map(|shape| self.as_seen(shape));
        for shape in seen {
            if !told.contains(&shape) {
                told.push(shape);
            }
        }
        told
    }

    /// A forgotten value without what is inside of an opaque type of another module, which no pattern here can name.
    fn as_seen(&self, shape: &Shape) -> Shape {
        match shape {
            Shape::One(Head::Creator(creator), _)
                if creator.variant.is_none()
                    && !self.is_list(*creator)
                    && !self.context.is_open(creator.item, self.item) =>
            {
                Shape::Any
            }
            Shape::One(head, parts) => {
                Shape::One(*head, parts.iter().map(|part| self.as_seen(part)).collect())
            }
            Shape::Or(alternatives) => Shape::Or(
                alternatives
                    .iter()
                    .map(|shape| self.as_seen(shape))
                    .collect(),
            ),
            Shape::Any => Shape::Any,
        }
    }

    /// Writes a forgotten value as a pattern.
    pub(crate) fn example(&self, shape: &Shape) -> String {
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
            Head::Float(sign, digits) => {
                let sign = if *sign == Sign::Minus { "-" } else { "" };
                format!("{sign}{}", self.text(*digits))
            }
            Head::Text(text) => format!("\"{}\"", self.text(*text).escape_default()),
            Head::Creator(creator) if self.is_list(*creator) => self.list_example(shape),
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

/// What to write instead of a pattern that does not fit every value.
fn instead(kind: ChoiceKind) -> &'static str {
    if kind == ChoiceKind::Let {
        "add an `else` for the other values, as in `let ... = ... else { return }`, or write a \
         `match` that covers all of them"
    } else {
        "write a name here instead of the pattern, and a `match` in the code that covers all values"
    }
}

struct Reports {
    warnings: Vec<Report>,
    error: Option<Report>,
}

fn head(sign: Sign, literal: Literal) -> Head {
    match literal {
        Literal::Bool(value) => Head::Bool(value),
        Literal::Char(value) => Head::Char(value),
        Literal::String(text) => Head::Text(text),
        Literal::Float { digits, .. } => Head::Float(sign, digits),
        Literal::Integer { value, .. } => {
            let value = i128::from(value);
            Head::Integer(if sign == Sign::Minus { -value } else { value })
        }
    }
}

/// The names of the fields that `creator` sets, if they have names.
fn field_names(creator: Creator, context: Context<'_>) -> Option<Vec<Symbol>> {
    let fields = match (context.declared(creator.item)?.definition, creator.variant) {
        (TypeDefinition::Record(fields), None) => fields,
        (TypeDefinition::Sum(variants), Some(name)) => {
            let variant = variants.iter().find(|variant| variant.name == name)?;
            let Payload::Labeled(fields) = &variant.payload else {
                return None;
            };
            fields
        }
        _ => return None,
    };
    Some(fields.iter().map(|field| field.name).collect())
}
