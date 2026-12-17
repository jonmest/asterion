//! The code of derived `Debug`, and of `Display` for an `opaque` type.

use asterion_span::NodeId;

use crate::code::tree::{Expr, ExprId, LocalId, TextPart};
use crate::derive::code::{Definition, Parts, Writer};

/// A value inside of another, with its name if it has one.
struct Part {
    name: Option<String>,
    value: ExprId,
    node: NodeId,
}

impl Writer<'_> {
    /// The text of a value. It looks like the code that creates the value.
    pub(super) fn text(&mut self, definition: &Definition, of: LocalId) -> ExprId {
        match definition {
            Definition::Record(fields) => {
                let fields = fields.iter().map(|(name, node)| Part {
                    name: Some(self.symbols.text(*name)),
                    value: self.field(of, *name, *node),
                    node: *node,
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
        let Some(variant) = parts.variant else {
            // An `opaque` type passes on what the type inside does (MOD-17).
            let node = parts.nodes.first().copied().unwrap_or(self.node);
            return self.call(values, node);
        };
        let mut all = Vec::new();
        for (position, (value, node)) in values.iter().zip(&parts.nodes).enumerate() {
            let labels = parts.labels.as_ref();
            let name = labels.and_then(|labels| labels.get(position));
            all.push(Part {
                name: name.map(|name| self.symbols.text(*name)),
                value: *value,
                node: *node,
            });
        }
        let name = self.symbols.text(variant);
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
