//! The code of derived `Debug`.

use asterion_span::NodeId;
use asterion_spec::library::paths::DEBUG;

use crate::code::tree::{Expr, ExprId, LocalId, TextPart};
use crate::derive::code::{Definition, Parts, Writer};
use crate::derive::json::Tree;
use crate::derive::signature::{self, DerivedFunction};
use crate::modules::names::Names;

/// A value inside of another, with its name if it has one.
struct Part {
    name: Option<String>,
    value: ExprId,
    node: NodeId,
}

impl Writer<'_> {
    /// What `debug` gives for a value, or `debug_parts`, which are the data of a log.
    pub(super) fn text_or_parts(
        &mut self,
        definition: &Definition,
        of: LocalId,
        names: &Names<'_>,
    ) -> Option<ExprId> {
        if self.function != DerivedFunction::Parts {
            return Some(self.text(definition, of));
        }
        let parts = signature::in_library(names, DEBUG, "DebugParts")?;
        Some(self.parts_for_debug(definition, of, &Tree::of(parts)))
    }

    /// The text of a value. It looks like the code that creates the value.
    fn text(&mut self, definition: &Definition, of: LocalId) -> ExprId {
        match definition {
            Definition::Record(fields) => {
                let fields = fields.iter().map(|field| Part {
                    name: Some(self.symbols.text(field.name)),
                    value: self.field(of, field.name, field.node),
                    node: field.node,
                });
                let fields: Vec<_> = fields.collect();
                let name = self.symbols.text(self.ty.name);
                self.with_parts(&name, fields)
            }
            Definition::Variants(all) => {
                let arms = all.iter().map(|parts| {
                    let (pattern, values) = self.open(parts, "part");
                    (pattern, self.variant(parts, &values))
                });
                let arms = arms.collect();
                let value = self.read(of);
                self.choose(value, arms)
            }
        }
    }

    fn variant(&mut self, parts: &Parts, values: &[ExprId]) -> ExprId {
        let mut all = Vec::new();
        for (position, (value, node)) in values.iter().zip(&parts.nodes).enumerate() {
            let labels = parts.labels.as_ref();
            let name = labels.and_then(|labels| labels.get(position));
            all.push(Part {
                name: name.map(|label| self.symbols.text(label.name)),
                value: *value,
                node: *node,
            });
        }
        let name = self.symbols.text(parts.variant);
        self.with_parts(&name, all)
    }

    /// `Circle(1)` or `Rectangle { width: 1, height: 2 }`
    fn with_parts(&mut self, name: &str, parts: Vec<Part>) -> ExprId {
        let has_names = parts.iter().any(|part| part.name.is_some());
        let (start, end) = match (parts.is_empty(), has_names) {
            (true, _) => ("", ""),
            (false, true) => (" { ", " }"),
            (false, false) => ("(", ")"),
        };
        let mut before = format!("{name}{start}");
        let mut text = Vec::new();
        for Part { name, value, node } in parts {
            let name = name.map(|name| format!("{name}: ")).unwrap_or_default();
            text.push(self.fixed(&format!("{before}{name}")));
            text.push(TextPart::Value(self.call(&[value], node)));
            ", ".clone_into(&mut before);
        }
        let end = if text.is_empty() {
            before.as_str()
        } else {
            end
        };
        text.push(self.fixed(end));
        self.add(Expr::Text(text.into()), self.node)
    }

    fn fixed(&self, text: &str) -> TextPart {
        TextPart::Fixed(self.symbols.intern(text))
    }
}
