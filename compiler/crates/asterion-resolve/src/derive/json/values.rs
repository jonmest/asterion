//! The code of derived `Encode` and `Decode` (TYP-26, TYP-39), and of `ToAttribute` and
//! `FromAttribute`, which use the same functions of `std/dynamo` in place of `std/encoding` (PRG-32).

use asterion_span::{ItemId, NodeId};
use asterion_spec::library::paths::{DYNAMO, ENCODING, ENCODING_DERIVED, ENCODING_READING};

use crate::code::tree::{
    Argument, Closure, ClosureForm, ClosureParameter, Expr, ExprId, Literal, LocalId,
};
use crate::derive::code::{Definition, Parts, Writer};
use crate::derive::signature::{self, Derivable};
use crate::modules::names::{Constructor, Names};

/// What the code uses of `std/encoding`, or of `std/dynamo`.
pub(crate) struct Json {
    pub(crate) tree: Tree,
    pub(super) decode_field: ItemId,
    /// What tells every mistake of a record at once. `std/dynamo` tells only the first.
    pub(super) each: Option<Each>,
    /// The name of the variant, for a sum type whose variants all hold nothing.
    pub(super) decode_choice: ItemId,
    /// The value as an object with the name in `type`, for every other sum type.
    pub(super) as_object: ItemId,
    pub(super) decode_variant: ItemId,
    pub(super) decode_value: ItemId,
    pub(super) unknown_variant: ItemId,
    pub(super) checked: ItemId,
}

/// What the code that writes a value uses.
pub(crate) struct Tree {
    /// The type `Value`, or `Attribute`, or `DebugParts` of `std/debug`, which has the same variants.
    ty: ItemId,
    /// The function that makes the value of a record. Without one, it is the variant `Object`.
    object: Option<ItemId>,
}

impl Tree {
    /// A type with the variants of `Value`.
    pub(in crate::derive) fn of(ty: ItemId) -> Self {
        Self { ty, object: None }
    }
}

/// The functions of `std/encoding` that read the fields of a record one by one, and fail after all of
/// them.
#[derive(Clone, Copy)]
pub(super) struct Each {
    /// Reads a field into a `Result`.
    pub(super) try_field: ItemId,
    /// Reads one of the values of a variant that have no names into a `Result`.
    pub(super) try_value: ItemId,
    /// No mistakes yet.
    pub(super) no_mistakes: ItemId,
    /// The mistakes before, and those in such a `Result`.
    pub(super) mistakes_with: ItemId,
    /// The value in such a `Result`, unless there are mistakes.
    pub(super) without: ItemId,
}

impl Json {
    pub(in crate::derive) fn find(names: &Names<'_>, of: Derivable) -> Option<Self> {
        let is_dynamo = of.module()? == DYNAMO;
        let (module, checking) = if is_dynamo {
            (DYNAMO, DYNAMO)
        } else {
            (ENCODING_DERIVED, ENCODING_READING)
        };
        let find = |name| signature::in_library(names, module, name);
        let tree = if is_dynamo {
            Tree {
                ty: find("Attribute")?,
                object: Some(find("object")?),
            }
        } else {
            Tree::of(signature::in_library(names, ENCODING, "Value")?)
        };
        Some(Self {
            tree,
            decode_field: find("decode_field")?,
            each: find("try_field")
                .zip(find("try_value"))
                .zip(find("no_mistakes"))
                .zip(find("mistakes_with"))
                .zip(find("without"))
                .map(
                    |((((try_field, try_value), no_mistakes), mistakes_with), without)| Each {
                        try_field,
                        try_value,
                        no_mistakes,
                        mistakes_with,
                        without,
                    },
                ),
            decode_choice: find("decode_choice")?,
            as_object: find("as_object")?,
            decode_variant: find("decode_variant")?,
            decode_value: find("decode_value")?,
            unknown_variant: find("unknown_variant")?,
            checked: signature::in_library(names, checking, "checked")?,
        })
    }
}

impl Writer<'_> {
    /// `fn(a) value`
    pub(in crate::derive) fn function_of(
        &mut self,
        parameters: Vec<ClosureParameter>,
        value: ExprId,
    ) -> ExprId {
        let closure = Closure {
            parameters,
            result: None,
            effects: None,
            value,
            form: ClosureForm::Fn,
        };
        self.add(Expr::Closure(Box::new(closure)), self.node)
    }

    /// The JSON of a value: `Object([("id", Encode.encode(self.id))])`
    pub(in crate::derive) fn encoded(
        &mut self,
        definition: &Definition,
        of: LocalId,
        json: &Tree,
    ) -> ExprId {
        if let Some(all) = definition.choices() {
            let name = self.name_of_choice(all, of);
            return self.json(json, "Text", name);
        }
        match definition {
            Definition::Record(fields) => {
                let mut entries = Vec::new();
                for field in fields {
                    let value = self.field(of, field.name, field.node);
                    let value = self.call(&[value], field.node);
                    entries.push(self.entry(&self.symbols.text(field.outside), value));
                }
                self.object(entries, json)
            }
            Definition::Variants(all) => {
                let arms = all.iter().map(|parts| {
                    let (pattern, values) = self.open(parts, "part");
                    (pattern, self.encoded_variant(parts, &values, json))
                });
                let arms = arms.collect();
                let value = self.read(of);
                self.choose(value, arms)
            }
        }
    }

    /// `{"type": "Placed", "id": 1}` or `{"type": "Paid", "values": [1, 2]}`. If a field has the name
    /// `type`, which only `Debug` allows, the fields are an object in `values` (PRG-33).
    fn encoded_variant(&mut self, parts: &Parts, values: &[ExprId], json: &Tree) -> ExprId {
        let name = self.string(&self.symbols.text(parts.outside));
        let name = self.json(json, "Text", name);
        let mut entries = vec![self.entry("type", name)];
        let encoded = values.iter().zip(&parts.nodes);
        let encoded: Vec<_> = encoded
            .map(|(value, node)| self.call(&[*value], *node))
            .collect();
        if let Some(labels) = &parts.labels {
            let labels = labels.iter().map(|label| self.symbols.text(label.outside));
            let labels: Vec<_> = labels.collect();
            let mut fields = Vec::new();
            for (label, value) in labels.iter().zip(encoded) {
                fields.push(self.entry(label, value));
            }
            if labels.iter().any(|label| label == "type") {
                let inside = self.object(fields, json);
                fields = vec![self.entry("values", inside)];
            }
            entries.extend(fields);
        } else if !encoded.is_empty() {
            let values = self.array(encoded);
            let values = self.json(json, "List", values);
            entries.push(self.entry("values", values));
        }
        self.object(entries, json)
    }

    pub(in crate::derive) fn call_function(
        &mut self,
        function: ItemId,
        values: &[ExprId],
    ) -> ExprId {
        let function = self.add(Expr::Function(function), self.node);
        self.apply(function, values, self.node)
    }

    pub(in crate::derive) fn apply(
        &mut self,
        function: ExprId,
        values: &[ExprId],
        node: NodeId,
    ) -> ExprId {
        let arguments = values.iter().map(|value| Argument {
            label: None,
            value: *value,
            node,
        });
        let arguments = arguments.collect();
        self.add(
            Expr::Call {
                function,
                arguments,
            },
            node,
        )
    }

    /// `Value.Text(value)`, or another variant of `Value`.
    fn json(&mut self, json: &Tree, variant: &str, value: ExprId) -> ExprId {
        let constructor = Constructor::Variant {
            of: json.ty,
            name: self.symbols.intern(variant),
        };
        let function = self.add(Expr::Constructor(constructor), self.node);
        self.apply(function, &[value], self.node)
    }

    /// `Value.Object([...])`, or `dynamo.object([...])`
    fn object(&mut self, entries: Vec<ExprId>, json: &Tree) -> ExprId {
        let entries = self.array(entries);
        match json.object {
            Some(object) => self.call_function(object, &[entries]),
            None => self.json(json, "Object", entries),
        }
    }

    /// `("name", value)`
    pub(in crate::derive) fn entry(&mut self, name: &str, value: ExprId) -> ExprId {
        let name = self.string(name);
        self.add(Expr::Tuple(Box::new([name, value])), self.node)
    }

    pub(in crate::derive) fn array(&mut self, elements: Vec<ExprId>) -> ExprId {
        let list = Expr::List {
            elements: elements.into(),
            rest: None,
        };
        self.add(list, self.node)
    }

    pub(super) fn number(&mut self, value: usize) -> ExprId {
        self.literal(Literal::Integer {
            value: u64::try_from(value).unwrap_or(u64::MAX),
            suffix: None,
        })
    }

    pub(in crate::derive) fn string(&mut self, text: &str) -> ExprId {
        self.literal(Literal::String(self.symbols.intern(text)))
    }
}
