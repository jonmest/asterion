//! The code of derived `Encode` and `Decode` (TYP-26, TYP-39).

use asterion_span::{ItemId, NodeId};
use asterion_spec::library::paths::{ENCODING, ENCODING_DERIVED};

use crate::code::tree::{
    Argument, Closure, ClosureForm, ClosureParameter, Expr, ExprId, Literal, LocalId,
};
use crate::derive::code::{Definition, Parts, Writer};
use crate::derive::signature;
use crate::modules::names::{Constructor, Names};

/// What the code uses of `std/encoding`.
pub(crate) struct Json {
    pub(crate) tree: Tree,
    pub(super) option: ItemId,
    pub(super) read_one: ItemId,
    pub(super) decode_field: ItemId,
    /// What tells every mistake of a record at once.
    pub(super) each: Each,
    /// The name of the variant, for a sum type whose values are texts.
    pub(super) decode_choice: ItemId,
    /// The name of the variant in the field that is the tag, for every other sum type.
    pub(super) decode_variant: ItemId,
    pub(super) unknown_variant: ItemId,
    /// A value that is made of nothing, unless there are names that the type does not have.
    pub(super) with_nothing_else: ItemId,
    pub(super) checked: ItemId,
}

/// What the code that writes a value uses.
pub(crate) struct Tree {
    /// The type `Value`, or `DebugParts` of `std/debug`, which has the same variants.
    ty: ItemId,
}

impl Tree {
    /// A type with the variants of `Value`.
    pub(in crate::derive) fn of(ty: ItemId) -> Self {
        Self { ty }
    }
}

/// The functions of `std/encoding` that read the fields of a record one by one, and fail after all of
/// them.
#[derive(Clone, Copy)]
pub(super) struct Each {
    /// Reads a field into a `Result`.
    pub(super) try_field: ItemId,
    /// No mistakes yet.
    pub(super) no_mistakes: ItemId,
    /// The mistakes for names that the type does not have (TYP-103).
    pub(super) unknown_fields: ItemId,
    /// The mistakes before, and those in such a `Result`.
    pub(super) mistakes_with: ItemId,
    /// The value in such a `Result`, unless there are mistakes.
    pub(super) without: ItemId,
}

impl Json {
    pub(in crate::derive) fn find(names: &Names<'_>) -> Option<Self> {
        let find = |name| signature::in_library(names, ENCODING_DERIVED, name);
        Some(Self {
            tree: Tree::of(signature::in_library(names, ENCODING, "Value")?),
            option: signature::in_prelude(names, "Option")?,
            read_one: find("read_one")?,
            decode_field: find("decode_field")?,
            each: Each {
                try_field: find("try_field")?,
                no_mistakes: find("no_mistakes")?,
                unknown_fields: find("unknown_fields")?,
                mistakes_with: find("mistakes_with")?,
                without: find("without")?,
            },
            decode_choice: find("decode_choice")?,
            decode_variant: find("decode_variant")?,
            unknown_variant: find("unknown_variant")?,
            with_nothing_else: find("with_nothing_else")?,
            checked: signature::in_library(names, ENCODING_DERIVED, "checked")?,
        })
    }
}

impl Writer<'_> {
    /// The field that has the name of the variant (TYP-102). The type reports one that is missing.
    pub(super) fn tag(&self) -> String {
        let tag = self.outside.tag;
        tag.map_or_else(|| "type".to_owned(), |tag| self.symbols.text(tag))
    }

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

    /// The value of a format that a value becomes: `Object([("id", Encode.encode(self.id))])`
    pub(in crate::derive) fn encoded(
        &mut self,
        definition: &Definition,
        of: LocalId,
        json: &Tree,
    ) -> ExprId {
        if self.outside.tag.is_none()
            && let Some(all) = definition.choices()
        {
            let name = self.name_of_choice(all, of);
            return self.json(json, "Text", name);
        }
        self.each_in_an_object(definition, of, json, Self::encoded_variant)
    }

    /// The parts of a value for a log (PRG-33). They have the names in the code, and nothing else: the name of a
    /// variant is the only name in its object.
    pub(in crate::derive) fn parts_for_debug(
        &mut self,
        definition: &Definition,
        of: LocalId,
        json: &Tree,
    ) -> ExprId {
        self.each_in_an_object(definition, of, json, Self::variant_for_debug)
    }

    /// A record as an object of its fields, or what `write` makes of the variant.
    fn each_in_an_object(
        &mut self,
        definition: &Definition,
        of: LocalId,
        json: &Tree,
        write: impl Fn(&mut Self, &Parts, &[ExprId], &Tree) -> ExprId,
    ) -> ExprId {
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
                    (pattern, write(self, parts, &values, json))
                });
                let arms = arms.collect();
                let value = self.read(of);
                self.choose(value, arms)
            }
        }
    }

    /// `{"kind": "Placed", "id": 1}`. A value without a name is a mistake that the type reports.
    fn encoded_variant(&mut self, parts: &Parts, values: &[ExprId], json: &Tree) -> ExprId {
        let name = self.string(&self.symbols.text(parts.outside));
        let name = self.json(json, "Text", name);
        let tag = self.tag();
        let mut entries = vec![self.entry(&tag, name)];
        entries.extend(self.fields_with_names(parts, values));
        self.object(entries, json)
    }

    /// The fields of a variant with their names.
    fn fields_with_names(&mut self, parts: &Parts, values: &[ExprId]) -> Vec<ExprId> {
        let labels = parts.labels.iter().flatten();
        let mut fields = Vec::new();
        for ((label, value), node) in labels.zip(values).zip(&parts.nodes) {
            let value = self.call(&[*value], *node);
            fields.push(self.entry(&self.symbols.text(label.outside), value));
        }
        fields
    }

    /// `"Open"`, `{"Paid": 5}`, `{"Moved": [1, 2]}`, or `{"Placed": {"id": 1}}`
    fn variant_for_debug(&mut self, parts: &Parts, values: &[ExprId], json: &Tree) -> ExprId {
        let name = self.symbols.text(parts.variant);
        let inside = if parts.labels.is_some() {
            let fields = self.fields_with_names(parts, values);
            self.object(fields, json)
        } else {
            let mut inside = Vec::new();
            for (value, node) in values.iter().zip(&parts.nodes) {
                inside.push(self.call(&[*value], *node));
            }
            match inside[..] {
                [] => {
                    let name = self.string(&name);
                    return self.json(json, "Text", name);
                }
                [only] => only,
                _ => {
                    let inside = self.array(inside);
                    self.json(json, "List", inside)
                }
            }
        };
        let entry = self.entry(&name, inside);
        self.object(vec![entry], json)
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

    /// `Value.Object([...])`
    fn object(&mut self, entries: Vec<ExprId>, json: &Tree) -> ExprId {
        let entries = self.array(entries);
        self.json(json, "Object", entries)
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
