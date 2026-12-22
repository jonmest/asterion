//! The code of derived `Encode` and `Decode` (TYP-26, TYP-39), and of `ToAttribute` and
//! `FromAttribute`, which use the same functions of `std/dynamo` in place of `std/json` (PRG-32).

use asterion_span::{Arena, ItemId, NodeId, Symbol};

use crate::code::pattern_tree::{Pattern, Sign};
use crate::code::tree::{
    Argument, Closure, ClosureForm, ClosureParameter, Expr, ExprId, FieldValue, Literal, LocalId,
    Located,
};
use crate::derive::code::{Definition, Parts, Writer};
use crate::derive::signature::{self, DYNAMO, Derivable, JSON};
use crate::lowering::Lowering;
use crate::modules::names::{Constructor, Names};
use crate::signature::{Payload, TypeDefinition};
use crate::types::{TypeId, TypeRef};

/// What the code uses of `std/json`, or of `std/dynamo`.
pub(super) struct Json {
    pub(super) tree: Tree,
    decode_field: ItemId,
    /// What tells every mistake of a record at once. `std/dynamo` tells only the first.
    each: Option<Each>,
    decode_variant: ItemId,
    decode_value: ItemId,
    unknown_variant: ItemId,
    checked: ItemId,
}

/// What the code that writes a value uses.
pub(super) struct Tree {
    /// The type `Json`, or `Attribute`, or `DebugParts` of `std/debug`, which has the same variants.
    ty: ItemId,
    /// The function that makes the value of a record. Without one, it is the variant `Object`.
    object: Option<ItemId>,
}

impl Tree {
    /// A type with the variants of `Json`.
    pub(super) fn of(ty: ItemId) -> Self {
        Self { ty, object: None }
    }
}

/// The functions of `std/json` that read the fields of a record one by one, and fail after all of
/// them.
#[derive(Clone, Copy)]
struct Each {
    /// Reads a field into a `Result`.
    try_field: ItemId,
    /// The mistake in such a `Result`, as an `Option`.
    mistake: ItemId,
    /// The value in such a `Result`, unless one of the mistakes is there.
    without: ItemId,
}

impl Json {
    pub(super) fn find(names: &Names<'_>, of: Derivable) -> Option<Self> {
        let module = of.module()?;
        let find = |name| signature::in_library(names, module, name);
        let tree = if module == DYNAMO {
            Tree {
                ty: find("Attribute")?,
                object: Some(find("object")?),
            }
        } else {
            Tree::of(find("Json")?)
        };
        Some(Self {
            tree,
            decode_field: find("decode_field")?,
            each: find("try_field")
                .zip(find("mistake"))
                .zip(find("without"))
                .map(|((try_field, mistake), without)| Each {
                    try_field,
                    mistake,
                    without,
                }),
            decode_variant: find("decode_variant")?,
            decode_value: find("decode_value")?,
            unknown_variant: find("unknown_variant")?,
            checked: find("checked")?,
        })
    }
}

/// What the code of `shape` uses of `std/json`.
struct Shapes<'types> {
    /// The type `Shape`.
    ty: ItemId,
    /// The function that gives the shape of the type of a parameter.
    shape_of: ItemId,
    /// The types that the declaration names.
    types: &'types Arena<Located<TypeRef>>,
}

impl Writer<'_> {
    /// What a type is read from: `Shape.Fields(fn() [("id", json.shape_of(fn(id: i32) ()))])`. The
    /// parts are in a function, because a type can have a part of its own type. An `opaque` type
    /// around another has the shape of the type inside (MOD-21).
    pub(super) fn shape(
        &mut self,
        definition: &TypeDefinition,
        lowering: &Lowering<'_>,
    ) -> Option<ExprId> {
        let json = Shapes {
            ty: signature::in_library(&lowering.names, JSON, "Shape")?,
            shape_of: signature::in_library(&lowering.names, JSON, "shape_of")?,
            types: &lowering.types,
        };
        Some(match definition {
            TypeDefinition::Alias(inside) | TypeDefinition::Wrapper(inside) => {
                self.shape_of(*inside, &json)
            }
            TypeDefinition::Record(fields) => {
                let fields = fields.iter().map(|field| (field.name, field.ty));
                let parts = self.shapes_of(fields, &json);
                self.shape_with("Fields", parts, &json)
            }
            TypeDefinition::Sum(variants) => {
                let mut choices = Vec::new();
                for variant in variants {
                    let parts = match &variant.payload {
                        Payload::Nothing => self.array(Vec::new()),
                        Payload::Labeled(fields) => {
                            let fields = fields.iter().map(|field| (field.name, field.ty));
                            self.shapes_of(fields, &json)
                        }
                        Payload::Positional(_) => {
                            let unknown = self.shape_named("AnyValue", &json);
                            let values = self.entry("values", unknown);
                            self.array(vec![values])
                        }
                    };
                    choices.push(self.entry(&self.symbols.text(variant.name), parts));
                }
                let choices = self.array(choices);
                self.shape_with("Variants", choices, &json)
            }
        })
    }

    /// `[("id", json.shape_of(fn(id: i32) ()))]`
    fn shapes_of(
        &mut self,
        fields: impl Iterator<Item = (Symbol, TypeId)>,
        json: &Shapes<'_>,
    ) -> ExprId {
        let mut parts = Vec::new();
        for (name, ty) in fields {
            let shape = self.shape_of(ty, json);
            parts.push(self.entry(&self.symbols.text(name), shape));
        }
        self.array(parts)
    }

    /// `json.shape_of(fn(value: i32) ())`, whose parameter says which type is meant.
    fn shape_of(&mut self, ty: TypeId, json: &Shapes<'_>) -> ExprId {
        let node = json.types[ty].node;
        let value = self.local(self.symbols.intern("value"));
        let parameter = ClosureParameter {
            pattern: self.pattern(Pattern::Variable(value, None)),
            annotation: Some(ty),
        };
        let nothing = self.add(Expr::Tuple(Box::default()), node);
        let closure = self.function_of(vec![parameter], nothing);
        let function = self.add(Expr::Function(json.shape_of), node);
        self.apply(function, &[closure], node)
    }

    /// `Shape.Fields(fn() parts)`, or another variant with a function in it.
    fn shape_with(&mut self, variant: &str, parts: ExprId, json: &Shapes<'_>) -> ExprId {
        let parts = self.function_of(Vec::new(), parts);
        let constructor = self.shape_named(variant, json);
        self.apply(constructor, &[parts], self.node)
    }

    /// `Shape.AnyValue`, or another variant.
    fn shape_named(&mut self, variant: &str, json: &Shapes<'_>) -> ExprId {
        let constructor = Constructor::Variant {
            of: json.ty,
            name: self.symbols.intern(variant),
        };
        self.add(Expr::Constructor(constructor), self.node)
    }

    /// `fn(a) value`
    pub(super) fn function_of(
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
}

impl Writer<'_> {
    /// The JSON of a value: `Object([("id", Encode.encode(self.id))])`
    pub(super) fn encoded(&mut self, definition: &Definition, of: LocalId, json: &Tree) -> ExprId {
        match definition {
            Definition::Record(fields) => {
                let mut entries = Vec::new();
                for (name, node) in fields {
                    let value = self.field(of, *name, *node);
                    let value = self.call(&[value], *node);
                    entries.push(self.entry(&self.symbols.text(*name), value));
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
        let name = self.string(&self.symbols.text(parts.variant));
        let name = self.json(json, "Text", name);
        let mut entries = vec![self.entry("type", name)];
        let encoded = values.iter().zip(&parts.nodes);
        let encoded: Vec<_> = encoded
            .map(|(value, node)| self.call(&[*value], *node))
            .collect();
        if let Some(labels) = &parts.labels {
            let labels = labels.iter().map(|label| self.symbols.text(*label));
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

    /// The value that some JSON stands for, after the function `check` of the module has seen it:
    /// `json.checked(Decode.decode(json), parse)`. A type that wraps another has no `definition`
    /// (MOD-21).
    pub(super) fn checked(
        &mut self,
        definition: Option<&Definition>,
        of: LocalId,
        check: Option<ItemId>,
        json: &Json,
    ) -> ExprId {
        let value = if let Some(definition) = definition {
            self.decoded(definition, of, json)
        } else {
            let whole = self.read(of);
            self.call(&[whole], self.node)
        };
        let Some(check) = check else { return value };
        let check = self.add(Expr::Function(check), self.node);
        self.call_function(json.checked, &[value, check])
    }

    /// The value that some JSON stands for: `Order { id: json.decode_field(json, "id") }`
    fn decoded(&mut self, definition: &Definition, of: LocalId, json: &Json) -> ExprId {
        match definition {
            Definition::Record(fields) => {
                let constructor = Constructor::Type(self.ty);
                self.fields(constructor, fields, of, json)
            }
            Definition::Variants(all) => {
                let mut arms = Vec::new();
                for parts in all {
                    let name = Literal::String(parts.variant);
                    let pattern = self.pattern(Pattern::Literal(Sign::Plus, name));
                    arms.push((pattern, self.decoded_variant(parts, of, json)));
                }
                let other = self.local(self.symbols.intern("other"));
                let pattern = self.pattern(Pattern::Variable(other, None));
                let other = self.read(other);
                arms.push((pattern, self.call_function(json.unknown_variant, &[other])));
                let whole = self.read(of);
                let name = self.call_function(json.decode_variant, &[whole]);
                self.choose(name, arms)
            }
        }
    }

    fn decoded_variant(&mut self, parts: &Parts, of: LocalId, json: &Json) -> ExprId {
        let constructor = Constructor::Variant {
            of: self.ty,
            name: parts.variant,
        };
        if let Some(labels) = &parts.labels {
            let fields = labels.iter().copied().zip(parts.nodes.iter().copied());
            let fields: Vec<_> = fields.collect();
            return self.fields(constructor, &fields, of, json);
        }
        let function = self.add(Expr::Constructor(constructor), self.node);
        if parts.nodes.is_empty() {
            return function;
        }
        let count = parts.nodes.len();
        let mut values = Vec::new();
        for (position, node) in parts.nodes.iter().enumerate() {
            let whole = self.read(of);
            let position = self.number(position);
            let count = self.number(count);
            let value = self.call_function(json.decode_value, &[whole, position, count]);
            values.push((value, *node));
        }
        let arguments = values.into_iter().map(|(value, node)| Argument {
            label: None,
            value,
            node,
        });
        let arguments = arguments.collect();
        let call = Expr::Call {
            function,
            arguments,
        };
        self.add(call, self.node)
    }

    /// The fields of a record or a variant. If there are several, each is read before the first
    /// failure goes on, so that it names every mistake:
    /// `match json.try_field(json, "id") { id => match json.try_field(json, "total") { total =>
    /// Order { id: json.without([json.mistake(id), json.mistake(total)], id),
    /// total: json.without([], total) } } }`
    fn fields(
        &mut self,
        constructor: Constructor,
        fields: &[(Symbol, NodeId)],
        of: LocalId,
        json: &Json,
    ) -> ExprId {
        let Some(each) = json.each.filter(|_| fields.len() > 1) else {
            return self.record(constructor, fields.iter().copied(), of, json.decode_field);
        };
        let mut results = Vec::new();
        for (name, node) in fields {
            let whole = self.read(of);
            let text = self.string(&self.symbols.text(*name));
            // At the field, so that a type without `Decode` is reported there.
            let function = self.add(Expr::Function(each.try_field), *node);
            let read = self.apply(function, &[whole, text], *node);
            results.push((self.local(*name), read));
        }
        let mistakes: Vec<_> = results
            .iter()
            .map(|(result, _)| {
                let result = self.read(*result);
                self.call_function(each.mistake, &[result])
            })
            .collect();
        let mut mistakes = Some(mistakes);
        let mut values = Vec::new();
        for ((name, node), (result, _)) in fields.iter().zip(&results) {
            let mistakes = self.array(mistakes.take().unwrap_or_default());
            let result = self.read(*result);
            let value = self.call_function(each.without, &[mistakes, result]);
            values.push(FieldValue {
                name: *name,
                value,
                node: *node,
            });
        }
        let record = Expr::Record {
            constructor,
            fields: values.into(),
        };
        let mut whole = self.add(record, self.node);
        for (result, read) in results.into_iter().rev() {
            let pattern = self.pattern(Pattern::Variable(result, None));
            whole = self.choose(read, vec![(pattern, whole)]);
        }
        whole
    }

    /// A record whose fields are read by `read`, which takes the whole and the name of the field.
    pub(super) fn record(
        &mut self,
        constructor: Constructor,
        fields: impl Iterator<Item = (Symbol, NodeId)>,
        of: LocalId,
        read: ItemId,
    ) -> ExprId {
        let mut values = Vec::new();
        for (name, node) in fields {
            let whole = self.read(of);
            let text = self.string(&self.symbols.text(name));
            // At the field, so that a type without `Decode` is reported there.
            let function = self.add(Expr::Function(read), node);
            let value = self.apply(function, &[whole, text], node);
            values.push(FieldValue { name, value, node });
        }
        let fields = values.into();
        self.add(
            Expr::Record {
                constructor,
                fields,
            },
            self.node,
        )
    }

    pub(super) fn call_function(&mut self, function: ItemId, values: &[ExprId]) -> ExprId {
        let function = self.add(Expr::Function(function), self.node);
        self.apply(function, values, self.node)
    }

    pub(super) fn apply(&mut self, function: ExprId, values: &[ExprId], node: NodeId) -> ExprId {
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

    /// `Json.Text(value)`, or another variant of `Json`.
    fn json(&mut self, json: &Tree, variant: &str, value: ExprId) -> ExprId {
        let constructor = Constructor::Variant {
            of: json.ty,
            name: self.symbols.intern(variant),
        };
        let function = self.add(Expr::Constructor(constructor), self.node);
        self.apply(function, &[value], self.node)
    }

    /// `Json.Object([...])`, or `dynamo.object([...])`
    fn object(&mut self, entries: Vec<ExprId>, json: &Tree) -> ExprId {
        let entries = self.array(entries);
        match json.object {
            Some(object) => self.call_function(object, &[entries]),
            None => self.json(json, "Object", entries),
        }
    }

    /// `("name", value)`
    fn entry(&mut self, name: &str, value: ExprId) -> ExprId {
        let name = self.string(name);
        self.add(Expr::Tuple(Box::new([name, value])), self.node)
    }

    pub(super) fn array(&mut self, elements: Vec<ExprId>) -> ExprId {
        let list = Expr::List {
            elements: elements.into(),
            rest: None,
        };
        self.add(list, self.node)
    }

    fn number(&mut self, value: usize) -> ExprId {
        self.literal(Literal::Integer {
            value: u64::try_from(value).unwrap_or(u64::MAX),
            suffix: None,
        })
    }

    pub(super) fn string(&mut self, text: &str) -> ExprId {
        self.literal(Literal::String(self.symbols.intern(text)))
    }
}
