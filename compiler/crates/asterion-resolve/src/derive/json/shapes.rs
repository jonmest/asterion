//! What a type looks like outside of the program, for the function `shape` of `Shaped` (TYP-56).

use asterion_span::{Arena, ItemId, Symbol};
use asterion_spec::library::paths::{ENCODING, ENCODING_DERIVED};

use crate::code::pattern_tree::Pattern;
use crate::code::tree::{ClosureParameter, Expr, ExprId, Literal, Located};
use crate::derive::code::Writer;
use crate::derive::signature;
use crate::lowering::Lowering;
use crate::modules::names::Constructor;
use crate::signature::{Field, Payload, Takes, TypeDefinition};
use crate::types::{NameStyle, TypeId, TypeRef};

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
    /// What a type looks like: `Shape.Fields(fn() [("id", derived.shape_of(fn(id: i32) ()))])`. The
    /// parts are in a function, because a type can have a part of its own type. An `opaque` type
    /// around another has the shape of the type inside (MOD-21).
    pub(in crate::derive) fn shape(
        &mut self,
        definition: &TypeDefinition,
        style: Option<NameStyle>,
        lowering: &Lowering<'_>,
    ) -> Option<ExprId> {
        let symbols = lowering.names.program.symbols;
        let outside = |field: &Field| (field.outside(style, symbols), field.ty);
        let json = Shapes {
            ty: signature::in_library(&lowering.names, ENCODING, "Shape")?,
            shape_of: signature::in_library(&lowering.names, ENCODING_DERIVED, "shape_of")?,
            types: &lowering.types,
        };
        Some(match definition {
            TypeDefinition::Alias(inside) | TypeDefinition::Wrapper(inside) => {
                self.shape_of(*inside, &json)
            }
            TypeDefinition::Record(fields) => {
                let parts = self.shapes_of(fields.iter().map(outside), &json);
                self.shape_with("Fields", parts, &json)
            }
            TypeDefinition::Sum(variants) => {
                let (others, named): (Vec<_>, Vec<_>) = variants
                    .iter()
                    .partition(|variant| variant.takes == Ok(Takes::AllOthers));
                let mut choices = Vec::new();
                for variant in named {
                    let parts = match &variant.payload {
                        Payload::Nothing => self.array(Vec::new()),
                        Payload::Labeled(fields) => {
                            self.shapes_of(fields.iter().map(outside), &json)
                        }
                        Payload::Positional(types) => {
                            let types = types.iter();
                            let shapes = types.map(|ty| self.shape_of(*ty, &json)).collect();
                            let shapes = self.array(shapes);
                            let together = self.shape_with("Together", shapes, &json);
                            let values = self.entry("values", together);
                            self.array(vec![values])
                        }
                    };
                    let name = symbols.text(variant.outside(style, symbols));
                    choices.push(self.entry(&name, parts));
                }
                let choices = self.array(choices);
                let choices = self.function_of(Vec::new(), choices);
                let takes_others = self.literal(Literal::Bool(!others.is_empty()));
                let constructor = self.shape_named("Variants", &json);
                self.apply(constructor, &[choices, takes_others], self.node)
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
}
