//! Patterns: what they compare, and where their variables get their values from.

use std::mem;

use asterion_core::{FieldPattern, Length, Literal, Pattern, PatternId};

use crate::code::statements::Code;
use crate::values;

/// What a pattern means for a value.
#[derive(Debug, Default)]
pub(crate) struct Meaning {
    /// What has to hold, in this order.
    pub(crate) conditions: Vec<Condition>,
    /// The variables that get their values after that.
    pub(crate) variables: Vec<Variable>,
    /// The variables that get their values while the conditions are checked, because it depends on
    /// them where the values are.
    pub(crate) assigned: Vec<String>,
}

/// A condition. `||` needs parentheses next to others.
#[derive(Debug)]
pub(crate) struct Condition {
    pub(crate) text: String,
    is_or: bool,
}

/// A variable of a pattern.
#[derive(Debug)]
pub(crate) struct Variable {
    pub(crate) name: String,
    pub(crate) value: String,
}

impl Meaning {
    /// Whether there are variables.
    pub(crate) fn has_variables(&self) -> bool {
        !self.variables.is_empty() || !self.assigned.is_empty()
    }

    /// All conditions together.
    pub(crate) fn condition(&self) -> String {
        if let [Condition { text, .. }] = &self.conditions[..] {
            return text.clone();
        }
        let conditions = self.conditions.iter().map(|Condition { text, is_or }| {
            if *is_or {
                format!("({text})")
            } else {
                text.clone()
            }
        });
        conditions.collect::<Vec<_>>().join(" && ")
    }

    fn expect(&mut self, text: String) {
        let is_or = false;
        self.conditions.push(Condition { text, is_or });
    }

    /// A single condition that also sets the variables.
    fn into_condition(mut self) -> String {
        for Variable { name, value } in mem::take(&mut self.variables) {
            self.expect(format!("({name} = {value}, true)"));
        }
        self.condition()
    }
}

impl Code<'_> {
    /// Compares a pattern with a value, which is a name or stands in parentheses.
    pub(crate) fn meaning(&self, pattern: PatternId, value: &str) -> Meaning {
        let mut meaning = Meaning::default();
        self.compare(pattern, value, &mut meaning);
        meaning
    }

    fn compare(&self, pattern: PatternId, value: &str, meaning: &mut Meaning) {
        match &self.body.patterns[pattern] {
            Pattern::Any | Pattern::Literal(Literal::Unit) => {}
            Pattern::Variable(variable, inner) => {
                meaning.variables.push(Variable {
                    name: self.variable(*variable).to_owned(),
                    value: value.to_owned(),
                });
                if let Some(inner) = inner {
                    self.compare(*inner, value, meaning);
                }
            }
            Pattern::Literal(Literal::Bool(true)) => meaning.expect(value.to_owned()),
            Pattern::Literal(Literal::Bool(false)) => meaning.expect(format!("!{value}")),
            Pattern::Literal(literal) => {
                let literal = values::literal(literal);
                meaning.expect(format!("{value} === {literal}"));
            }
            Pattern::Tuple(parts) => {
                for (position, part) in parts.iter().enumerate() {
                    self.compare(*part, &format!("{value}[{position}]"), meaning);
                }
            }
            Pattern::Array {
                elements,
                length,
                rest,
            } => {
                let count = elements.len();
                match length {
                    Length::Same => meaning.expect(format!("{value}.length === {count}")),
                    Length::SameOrMore if count == 0 => {}
                    Length::SameOrMore => meaning.expect(format!("{value}.length >= {count}")),
                }
                for (position, element) in elements.iter().enumerate() {
                    self.compare(*element, &format!("{value}[{position}]"), meaning);
                }
                if let Some(rest) = rest {
                    self.compare(*rest, &format!("{value}.slice({count})"), meaning);
                }
            }
            Pattern::Fields { variant, fields } => {
                if let Some(variant) = variant {
                    let tag = values::string(variant);
                    meaning.expect(format!("{value}.tag === {tag}"));
                }
                for FieldPattern { name, pattern } in fields {
                    let field = values::field(variant.as_deref(), name);
                    self.compare(*pattern, &format!("{value}.{field}"), meaning);
                }
            }
            Pattern::Wrapped(inner) => self.compare(*inner, value, meaning),
            Pattern::Or(alternatives) => self.alternatives(alternatives, value, meaning),
        }
    }

    fn alternatives(&self, alternatives: &[PatternId], value: &str, meaning: &mut Meaning) {
        let mut conditions = Vec::new();
        for (position, alternative) in alternatives.iter().enumerate() {
            let alternative = self.meaning(*alternative, value);
            // All alternatives have the same variables.
            if position == 0 {
                let variables = alternative.variables.iter();
                let names = variables.map(|variable| variable.name.clone());
                meaning.assigned.extend(names);
                meaning
                    .assigned
                    .extend(alternative.assigned.iter().cloned());
            }
            let condition = alternative.into_condition();
            if condition.is_empty() {
                // This one always fits, so the others after it are never needed.
                if conditions.is_empty() {
                    return;
                }
                conditions.push("true".to_owned());
                break;
            }
            conditions.push(condition);
        }
        meaning.conditions.push(Condition {
            text: conditions.join(" || "),
            is_or: true,
        });
    }
}
