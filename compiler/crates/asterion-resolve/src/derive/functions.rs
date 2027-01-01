//! The signature of the function that `deriving` writes for a trait.

use asterion_diag::ErrorReported;
use asterion_span::{ItemId, NodeId};
use asterion_spec::library::paths::{
    ARGS_READER, DATABASE, DATABASE_CELL, DATABASE_QUERY, DATABASE_ROW, DEBUG, ENCODING,
    TESTING_ARBITRARY,
};

use super::signature::{self, Derivable};
use crate::lowering::Lowering;
use crate::modules::names::{Definition, Primitive};
use crate::signature::{Bound, FunctionSignature, Generic, Parameter};
use crate::types::{EffectRef, ParamId, Row, TypeId, TypeRef};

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
            Derivable::Encode => (target, self.library_type(ENCODING, "Value", place)),
            Derivable::Decode => {
                effects = self.failing_as(ENCODING, "DecodeError", place);
                (self.library_type(ENCODING, "Value", place), target)
            }
            Derivable::FromRow | Derivable::FromColumn => {
                effects = self.failing_as(DATABASE, "DatabaseError", place);
                (self.of_database(of, place), target)
            }
            Derivable::ToRow | Derivable::ToSql => (target, self.of_database(of, place)),
            Derivable::Shaped => (target, self.library_type(ENCODING, "Shape", place)),
            Derivable::Arguments => (target, self.reader(place)),
            Derivable::Arbitrary => {
                effects = self.choosing(place);
                (target, target)
            }
        };
        let names = signature::parameters(of, self.names.program.symbols).into_iter();
        FunctionSignature {
            parameters: names
                .map(|name| Parameter {
                    name,
                    ty: taken,
                    default: None,
                    values_from: None,
                })
                .collect(),
            result,
            effects,
            finds_effects: false,
        }
    }

    /// The type of `std/database` that a trait reads from or writes.
    fn of_database(&mut self, of: Derivable, place: Place) -> TypeId {
        let (module, name) = if of == Derivable::FromRow {
            (DATABASE_ROW, "Row")
        } else if of == Derivable::FromColumn {
            (DATABASE_CELL, "ColumnCell")
        } else if of == Derivable::ToRow {
            (DATABASE_QUERY, "WrittenRow")
        } else {
            (DATABASE_QUERY, "SqlPart")
        };
        self.library_type(module, name, place)
    }

    /// The signature of `debug_parts` of `Debug`.
    pub(super) fn parts_function(&mut self, place: Place) -> FunctionSignature {
        let name = self.names.program.symbols.intern("self");
        FunctionSignature {
            parameters: vec![Parameter {
                name,
                ty: place.target,
                default: None,
                values_from: None,
            }],
            result: self.library_type(DEBUG, "DebugParts", place),
            effects: Row::default(),
            finds_effects: false,
        }
    }

    /// The signature of `_hash` of `Ord`.
    pub(super) fn hash_function(&mut self, place: Place) -> FunctionSignature {
        let name = self.names.program.symbols.intern("self");
        FunctionSignature {
            parameters: vec![Parameter {
                name,
                ty: place.target,
                default: None,
                values_from: None,
            }],
            result: self.add_type(TypeRef::Primitive(Primitive::U64), place.node),
            effects: Row::default(),
            finds_effects: false,
        }
    }

    /// The signature of `read` of `Decode`, and its reader type parameter at `index`.
    pub(super) fn reading_function(
        &mut self,
        place: Place,
        index: usize,
    ) -> (FunctionSignature, Generic) {
        let node = place.node;
        let symbol = self.names.program.symbols;
        let parameter = ParamId::new(index);
        let reader = self.add_type(TypeRef::Param(parameter), node);
        let name = symbol.intern("reader");
        let result = self.option_type(place, node);
        let bound = self.library_bound(ENCODING, "ValueReader", place);
        let generic = Generic {
            name: symbol.intern("R"),
            is_once: false,
            stands_for: None,
            bounds: vec![bound],
            node,
        };
        let signature = FunctionSignature {
            parameters: vec![Parameter {
                name,
                ty: reader,
                default: None,
                values_from: None,
            }],
            result,
            effects: Row::default(),
            finds_effects: false,
        };
        (signature, generic)
    }

    /// The signature of `write` of `Encode`, and its writer type parameter at `index`.
    pub(super) fn writing_function(
        &mut self,
        place: Place,
        index: usize,
    ) -> (FunctionSignature, Generic) {
        let node = place.node;
        let symbol = self.names.program.symbols;
        let parameter = ParamId::new(index);
        let writer = self.add_type(TypeRef::Param(parameter), node);
        let unit = self.add_type(TypeRef::Primitive(Primitive::Unit), node);
        let bound = self.library_bound(ENCODING, "ValueWriter", place);
        let generic = Generic {
            name: symbol.intern("R"),
            is_once: false,
            stands_for: None,
            bounds: vec![bound],
            node,
        };
        let signature = FunctionSignature {
            parameters: vec![
                Parameter {
                    name: symbol.intern("self"),
                    ty: place.target,
                    default: None,
                    values_from: None,
                },
                Parameter {
                    name: symbol.intern("writer"),
                    ty: writer,
                    default: None,
                    values_from: None,
                },
            ],
            result: unit,
            effects: Row::default(),
            finds_effects: false,
        };
        (signature, generic)
    }

    /// `Option[Self]`, for a function that may not fit.
    fn option_type(&mut self, place: Place, node: NodeId) -> TypeId {
        let found = signature::in_prelude(&self.names, "Option");
        let option = match found {
            Some(item) => TypeRef::Named(item, Box::new([place.target])),
            None => TypeRef::Error(place.of.err().unwrap_or_else(|| self.missing(node))),
        };
        self.add_type(option, node)
    }

    /// A bound on a trait of a module of the library.
    fn library_bound(&mut self, module: &str, name: &str, place: Place) -> Bound {
        let of = match signature::in_library(&self.names, module, name) {
            Some(item) => Ok(item),
            None => Err(place.of.err().unwrap_or_else(|| self.missing(place.node))),
        };
        Bound {
            of,
            bindings: Vec::new(),
            node: place.node,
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
    fn choosing(&mut self, Place { node, of, .. }: Place) -> Row {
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
                error: Some(of.err().unwrap_or_else(|| self.missing(node))),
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
