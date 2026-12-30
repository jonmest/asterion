//! What a type looks like outside of the program, for the function `shape` of `Shaped` (TYP-56).

use asterion_span::{Arena, ItemId, SymbolTable};
use asterion_spec::library::paths::{ENCODING, ENCODING_DERIVED};

use crate::code::pattern_tree::Pattern;
use crate::code::tree::{ClosureParameter, Expr, ExprId, FieldValue, Literal, Located};
use crate::derive::code::Writer;
use crate::derive::signature;
use crate::lowering::Lowering;
use crate::modules::names::Constructor;
use crate::signature::{Field, Payload, Takes, TypeDefinition, Variant};
use crate::types::{TypeId, TypeRef};

/// What the code of `shape` uses of `std/encoding`.
struct Shapes<'types> {
    /// The type `Shape`.
    ty: ItemId,
    /// The function that gives the shape of the type of a parameter.
    shape_of: ItemId,
    /// The types that the declaration names.
    types: &'types Arena<Located<TypeRef>>,
}

impl Writer<'_> {
    /// What a type looks like: `Shape.Fields { fields: fn() [("id", derived.shape_of(fn(id: i32) ()))], .. }`.
    /// The parts are in a function, because a type can have a part of its own type. An `opaque` type
    /// around another has the shape of the type inside (MOD-21).
    pub(in crate::derive) fn shape(
        &mut self,
        definition: &TypeDefinition,
        lowering: &Lowering<'_>,
    ) -> Option<ExprId> {
        let symbols = lowering.names.program.symbols;
        let style = self.outside.style;
        let json = Shapes {
            ty: signature::in_library(&lowering.names, ENCODING, "Shape")?,
            shape_of: signature::in_library(&lowering.names, ENCODING_DERIVED, "shape_of")?,
            types: &lowering.types,
        };
        let ignores_unknown = self.outside.ignores_unknown;
        Some(match definition {
            TypeDefinition::Alias(inside) | TypeDefinition::Wrapper(inside) => {
                self.shape_of(*inside, &json)
            }
            TypeDefinition::Record(fields) => self.shape_of_record(fields, symbols, &json),
            TypeDefinition::Sum(variants) => {
                let (others, declared): (Vec<_>, Vec<_>) = variants
                    .iter()
                    .partition(|variant| variant.takes == Ok(Takes::AllOthers));
                let takes_others = self.literal(Literal::Bool(!others.is_empty()));
                let takes_others = ("takes_others", takes_others);
                let name = |variant: &Variant| symbols.text(variant.outside(style, symbols));
                if self.outside.tag.is_none() {
                    let names = declared.into_iter().map(|it| self.string(&name(it)));
                    let names = names.collect();
                    let names = self.array(names);
                    let names = self.function_of(Vec::new(), names);
                    return Some(self.shape_named(
                        "Names",
                        &[("names", names), takes_others],
                        &json,
                    ));
                }
                let mut choices = Vec::new();
                for variant in declared {
                    let parts = match &variant.payload {
                        Payload::Labeled(fields) => self.shapes_of(fields, symbols, &json),
                        // A value without a name is a mistake that the type reports.
                        Payload::Nothing | Payload::Positional(_) => self.array(Vec::new()),
                    };
                    choices.push(self.entry(&name(variant), parts));
                }
                let choices = self.array(choices);
                let choices = self.function_of(Vec::new(), choices);
                let tag = self.tag();
                let tag = self.string(&tag);
                let ignores_unknown = self.literal(Literal::Bool(ignores_unknown));
                let parts = [
                    ("tag", tag),
                    ("variants", choices),
                    takes_others,
                    ("ignores_unknown", ignores_unknown),
                ];
                self.shape_named("Variants", &parts, &json)
            }
        })
    }

    /// `Shape.Fields { fields: fn() [("userId", ..)], in_code: fn() ["user_id"], ignores_unknown: false }`
    fn shape_of_record(
        &mut self,
        fields: &[Field],
        symbols: &SymbolTable,
        json: &Shapes<'_>,
    ) -> ExprId {
        let parts = self.shapes_of(fields, symbols, json);
        let parts = self.function_of(Vec::new(), parts);
        let names = fields.iter().map(|field| symbols.text(field.name));
        let names = names.map(|name| self.string(&name)).collect();
        let names = self.array(names);
        let names = self.function_of(Vec::new(), names);
        let ignores_unknown = self.literal(Literal::Bool(self.outside.ignores_unknown));
        let parts = [
            ("fields", parts),
            ("in_code", names),
            ("ignores_unknown", ignores_unknown),
        ];
        self.shape_named("Fields", &parts, json)
    }

    /// `[("id", json.shape_of(fn(id: i32) ()))]`
    fn shapes_of(&mut self, fields: &[Field], symbols: &SymbolTable, json: &Shapes<'_>) -> ExprId {
        let mut parts = Vec::new();
        for field in fields {
            let shape = self.shape_of(field.ty, json);
            let name = field.outside(self.outside.style, symbols);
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

    /// `Shape.Fields { fields: .., ignores_unknown: false }`, or another variant with its fields.
    fn shape_named(
        &mut self,
        variant: &str,
        fields: &[(&str, ExprId)],
        json: &Shapes<'_>,
    ) -> ExprId {
        let constructor = Constructor::Variant {
            of: json.ty,
            name: self.symbols.intern(variant),
        };
        let fields = fields.iter().map(|(name, value)| FieldValue {
            name: self.symbols.intern(name),
            value: *value,
            node: self.node,
        });
        let fields = fields.collect();
        self.add(
            Expr::Record {
                constructor,
                fields,
            },
            self.node,
        )
    }
}
