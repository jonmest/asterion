//! What a value that comes from foreign code has to look like (FFI-23).

use asterion_resolve::{Payload, Primitive, TypeDefinition, TypeId};
use asterion_span::{ItemId, Symbol};

use crate::context::Context;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written::{Source, Written};

/// What a value from foreign code has to be. The program checks it while it runs, because the
/// compiler cannot look into foreign code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// `Unit`, `Bool`, `Char`, `String`, or a number.
    Primitive(Primitive),
    /// An array of values with this shape.
    Array(Box<Shape>),
    /// A record with these fields.
    Record(Vec<(Symbol, Shape)>),
    /// A type parameter. Foreign code only passes on the values that it got for it, so there is
    /// nothing to check.
    Unchecked,
}

/// A type whose values foreign code cannot create yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoShape {
    Never,
    Tuple,
    Function,
    /// A type with variants, such as `Option`.
    Sum,
    /// Only the module of an `opaque` type creates its values (MOD-14).
    Opaque,
    /// A record that contains itself.
    Endless,
    /// A function that foreign code calls has effects.
    Effects,
    /// A function inside of a value would get values that nothing checks.
    NotChecked,
    /// The type has a mistake, which is reported there.
    Broken,
}

impl NoShape {
    /// The start of a message that ends with "not supported yet". `None` if nothing is to report.
    pub(crate) fn what(self) -> Option<&'static str> {
        match self {
            Self::Never => Some("foreign functions that never return are"),
            Self::Tuple => Some("tuples from foreign code are"),
            Self::Function => Some("functions from foreign code are"),
            Self::Sum => Some("types with variants from foreign code are"),
            Self::Opaque => Some("`opaque` types from foreign code are"),
            Self::Endless => Some("records from foreign code that contain themselves are"),
            Self::Effects => Some("effects in functions that foreign code calls are"),
            Self::NotChecked => Some("values that foreign code creates are"),
            Self::Broken => None,
        }
    }
}

/// Finds the shape of a type.
pub(crate) struct Shapes<'program, 'state> {
    pub(crate) context: &'state Context<'program>,
    pub(crate) types: &'state mut Types,
    /// The declaration with the foreign function.
    pub(crate) item: ItemId,
    /// The records around the type that is looked at.
    pub(crate) inside: Vec<ItemId>,
}

impl Shapes<'_, '_> {
    pub(crate) fn of(&mut self, ty: TyId) -> Result<Shape, NoShape> {
        match self.types.get(ty).clone() {
            Ty::Primitive(Primitive::Never) => Err(NoShape::Never),
            Ty::Primitive(primitive) => Ok(Shape::Primitive(primitive)),
            Ty::Array(element) => Ok(Shape::Array(Box::new(self.of(element)?))),
            Ty::Param(_) => Ok(Shape::Unchecked),
            Ty::Named(item, arguments) => self.named(item, &arguments),
            Ty::Tuple(_) => Err(NoShape::Tuple),
            Ty::Function(_) => Err(NoShape::Function),
            Ty::Error(_) | Ty::Associated(_) | Ty::Row(_) | Ty::Effect(..) | Ty::Variable(_) => {
                Err(NoShape::Broken)
            }
        }
    }

    fn named(&mut self, item: ItemId, arguments: &[TyId]) -> Result<Shape, NoShape> {
        let Some(declared) = self.context.declared(item) else {
            return Err(NoShape::Broken);
        };
        let fields = match declared.definition {
            TypeDefinition::Record(fields) => fields,
            TypeDefinition::Sum(_) => return Err(NoShape::Sum),
            TypeDefinition::Wrapper(_) => return Err(NoShape::Opaque),
            // A name for another type was replaced by that type.
            TypeDefinition::Alias(_) => return Err(NoShape::Broken),
        };
        if !self.context.is_open(item, self.item) {
            return Err(NoShape::Opaque);
        }
        if self.inside.contains(&item) {
            return Err(NoShape::Endless);
        }
        self.inside.push(item);
        let source = Source::new(declared.signature, arguments);
        let mut shapes = Vec::new();
        for field in fields {
            let ty = Written::silent(*self.context, self.item, self.types, |written| {
                written.ty(field.ty, source)
            });
            shapes.push((field.name, self.of(ty)?));
        }
        self.inside.pop();
        Ok(Shape::Record(shapes))
    }

    /// What is not supported yet about a function inside of a value that foreign code gets. Such a
    /// function can only get values that were passed to the foreign code, because nothing checks
    /// what it is called with. The fields and variants of the types in the value are looked at too.
    pub(crate) fn function_inside(&mut self, ty: TyId) -> Option<NoShape> {
        let content = self.types.get(ty).clone();
        if let Ty::Function(function) = &content {
            if !is_pure(self.types, function.row) {
                return Some(NoShape::Effects);
            }
            let types = &*self.types;
            let mut parameters = function.parameters.iter();
            let is_passed_on =
                parameters.all(|ty| matches!(types.get(*ty), Ty::Param(_) | Ty::Error(_)));
            if !is_passed_on {
                return Some(NoShape::NotChecked);
            }
            return self.function_inside(function.result);
        }
        // A function in a type argument counts, wherever the type uses the argument.
        let in_parts = content.parts().find_map(|part| self.function_inside(part));
        if in_parts.is_some() {
            return in_parts;
        }
        let Ty::Named(item, arguments) = &content else {
            return None;
        };
        self.function_in_declared(*item, arguments)
    }

    fn function_in_declared(&mut self, item: ItemId, arguments: &[TyId]) -> Option<NoShape> {
        if self.inside.contains(&item) {
            return None;
        }
        let declared = self.context.declared(item)?;
        let written: Vec<TypeId> = match declared.definition {
            TypeDefinition::Record(fields) => fields.iter().map(|field| field.ty).collect(),
            TypeDefinition::Sum(variants) => {
                let payloads = variants.iter().map(|variant| &variant.payload);
                payloads.flat_map(types_in).collect()
            }
            TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => vec![*ty],
        };
        self.inside.push(item);
        let source = Source::new(declared.signature, arguments);
        let mut found = None;
        for ty in written {
            let ty = Written::silent(*self.context, self.item, self.types, |written| {
                written.ty(ty, source)
            });
            found = self.function_inside(ty);
            if found.is_some() {
                break;
            }
        }
        self.inside.pop();
        found
    }
}

/// The types that a variant is written with.
fn types_in(payload: &Payload) -> Vec<TypeId> {
    match payload {
        Payload::Nothing => Vec::new(),
        Payload::Positional(types) => types.clone(),
        Payload::Labeled(fields) => fields.iter().map(|field| field.ty).collect(),
    }
}

/// Whether a function with these effects has none.
pub(crate) fn is_pure(types: &Types, row: TyId) -> bool {
    matches!(types.get(row), Ty::Row(row) if row.effects.is_empty())
}
