//! What a value that comes from foreign code has to look like (FFI-23).

use asterion_resolve::{Primitive, TypeDefinition};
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
}
