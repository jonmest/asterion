//! The signature of the function that `deriving` writes for a trait.

use asterion_diag::ErrorReported;
use asterion_span::{ItemId, NodeId};
use asterion_spec::library::paths::{
    ARGS_READER, CSV, DATABASE, DATABASE_TYPES, DEBUG, DYNAMO, JSON, TESTING_ARBITRARY,
};

use super::signature::{self, Derivable};
use crate::lowering::Lowering;
use crate::modules::names::{Definition, Primitive};
use crate::signature::{FunctionSignature, Parameter};
use crate::types::{EffectRef, Row, TypeId, TypeRef};

/// The type with `deriving`, and the place of the trait.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) target: TypeId,
    pub(super) node: NodeId,
    /// The trait, or the proof that a problem with it was reported.
    pub(super) of: Result<ItemId, ErrorReported>,
}

impl Lowering<'_> {
    /// The signature of the function that the compiler writes for a trait.
    pub(super) fn derived_function(&mut self, of: Derivable, place: Place) -> FunctionSignature {
        let target = place.target;
        let node = place.node;
        let stated = place.of;
        let mut effects = Row::default();
        let boolean = self.add_type(TypeRef::Primitive(Primitive::Bool), node);
        let text = self.add_type(TypeRef::Primitive(Primitive::String), node);
        let (taken, result) = match of {
            Derivable::Eq => (target, boolean),
            Derivable::Debug | Derivable::Display => (target, text),
            Derivable::Ord => {
                let ordering = signature::in_prelude(&self.names, "Ordering");
                (target, self.derived_type(ordering, stated, node))
            }
            Derivable::Encode => (target, self.library_type(JSON, "Json", place)),
            Derivable::Decode => {
                effects = self.failing_as(JSON, "DecodeError", place);
                (self.library_type(JSON, "Json", place), target)
            }
            Derivable::FromRow => {
                effects = self.failing_as(DATABASE, "DatabaseError", place);
                (self.library_type(DATABASE, "Row", place), target)
            }
            Derivable::FromColumn => {
                effects = self.failing_with(text, node);
                (self.library_type(DATABASE_TYPES, "Cell", place), target)
            }
            Derivable::ToPart => (target, self.library_type(DATABASE, "Part", place)),
            Derivable::FromField => {
                effects = self.failing_with(text, node);
                (text, target)
            }
            Derivable::FromCsv => {
                effects = self.failing_as(CSV, "CsvError", place);
                (self.library_type(CSV, "Row", place), target)
            }
            Derivable::Arguments => (target, self.reader(place)),
            Derivable::Arbitrary => {
                effects = self.choosing(node);
                (target, target)
            }
            Derivable::ToAttribute => (target, self.library_type(DYNAMO, "Attribute", place)),
            Derivable::FromAttribute => {
                effects = self.failing_as(JSON, "DecodeError", place);
                (self.library_type(DYNAMO, "Attribute", place), target)
            }
        };
        let names = signature::parameters(of, self.names.program.symbols).into_iter();
        FunctionSignature {
            parameters: names
                .map(|name| Parameter {
                    name,
                    ty: taken,
                    default: None,
                })
                .collect(),
            result,
            effects,
            finds_effects: false,
        }
    }

    /// The signature of `shape` of `Decode`.
    pub(super) fn shape_function(&mut self, place: Place) -> FunctionSignature {
        FunctionSignature {
            parameters: Vec::new(),
            result: self.library_type(JSON, "Shape", place),
            effects: Row::default(),
            finds_effects: false,
        }
    }

    /// The signature of `is_text` of `Encode`.
    pub(super) fn is_text_function(&mut self, place: Place) -> FunctionSignature {
        FunctionSignature {
            parameters: Vec::new(),
            result: self.add_type(TypeRef::Primitive(Primitive::Bool), place.node),
            effects: Row::default(),
            finds_effects: false,
        }
    }

    /// The signature of `debug_parts` of `Debug`.
    pub(super) fn parts_function(&mut self, place: Place) -> FunctionSignature {
        let name = self.names.program.symbols.intern("self");
        FunctionSignature {
            parameters: vec![Parameter {
                name,
                ty: place.target,
                default: None,
            }],
            result: self.library_type(DEBUG, "DebugParts", place),
            effects: Row::default(),
            finds_effects: false,
        }
    }

    /// The type of a derived trait's library type, or the proof that it was reported.
    pub(super) fn derived_type(
        &mut self,
        found: Option<ItemId>,
        stated: Result<ItemId, ErrorReported>,
        node: NodeId,
    ) -> TypeId {
        match (found, stated) {
            (Some(item), _) => {
                let ty = TypeRef::Named(item, Box::default());
                self.add_type(ty, node)
            }
            (None, Err(error)) => self.add_type(TypeRef::Error(error), node),
            (None, Ok(_)) => {
                let error = self.missing(node);
                self.add_type(TypeRef::Error(error), node)
            }
        }
    }

    /// A library type of a derived function, or its missing error.
    pub(super) fn library_type(&mut self, module: &str, name: &str, place: Place) -> TypeId {
        let found = signature::in_library(&self.names, module, name);
        self.derived_type(found, place.of, place.node)
    }

    /// `Reader[Options]` of `std/system/args`.
    fn reader(&mut self, place: Place) -> TypeId {
        let Place { target, node, of } = place;
        let reader = match (
            signature::in_library(&self.names, ARGS_READER, "Reader"),
            of,
        ) {
            (Some(item), _) => TypeRef::Named(item, Box::new([target])),
            (None, Err(error)) => TypeRef::Error(error),
            (None, Ok(_)) => TypeRef::Error(self.missing(node)),
        };
        self.add_type(reader, node)
    }

    /// `Choices` of `std/testing`.
    fn choosing(&mut self, node: NodeId) -> Row {
        match signature::in_library(&self.names, TESTING_ARBITRARY, "Choices") {
            Some(effect) => Row {
                effects: Box::new([EffectRef {
                    effect,
                    arguments: Box::default(),
                    node,
                }]),
                ..Row::default()
            },
            None => Row {
                error: Some(self.missing(node)),
                ..Row::default()
            },
        }
    }

    /// `Fail` of a type of the library.
    fn failing_as(&mut self, module: &str, error: &str, place: Place) -> Row {
        let error = self.library_type(module, error, place);
        self.failing_with(error, place.node)
    }

    /// `Fail[error]`
    pub(super) fn failing_with(&mut self, error: TypeId, node: NodeId) -> Row {
        let fail = self.names.program.symbols.intern("Fail");
        match self.names.find_in_prelude(fail) {
            Some(Definition::Effect(effect)) => Row {
                effects: Box::new([EffectRef {
                    effect,
                    arguments: Box::new([error]),
                    node,
                }]),
                ..Row::default()
            },
            _ => Row {
                error: Some(self.missing(node)),
                ..Row::default()
            },
        }
    }
}
