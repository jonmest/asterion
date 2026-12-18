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
    Record(Vec<FieldShape>),
    /// A type parameter. Foreign code only passes on the values that it got for it, so there is
    /// nothing to check.
    Unchecked,
}

/// A field of a record from foreign code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldShape {
    /// Its name.
    pub name: Symbol,
    /// What its value has to look like.
    pub shape: Shape,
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
    /// A type that a trait chooses, as `T.Item`.
    Associated,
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
            Self::Never => Some("values of the type `Never` from foreign code are"),
            Self::Associated => Some("types that a trait chooses in foreign functions are"),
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
    pub(crate) inside: Vec<TyId>,
    /// The types in which functions were looked for, in the value that is looked at now.
    pub(crate) visited: Vec<TyId>,
}

/// How many records can be inside of each other. A type that grows without end, which is reported
/// elsewhere (TYP-32), stops here.
const DEPTH: usize = 64;

/// How many types are looked at for functions in one value.
const VISITS: usize = 1024;

impl Shapes<'_, '_> {
    pub(crate) fn of(&mut self, ty: TyId) -> Result<Shape, NoShape> {
        match self.types.get(ty).clone() {
            Ty::Primitive(Primitive::Never) => Err(NoShape::Never),
            Ty::Primitive(primitive) => Ok(Shape::Primitive(primitive)),
            Ty::Array(element) => Ok(Shape::Array(Box::new(self.of(element)?))),
            Ty::Param(_) => Ok(Shape::Unchecked),
            Ty::Named(item, arguments) => {
                if self.inside.contains(&ty) || self.inside.len() >= DEPTH {
                    return Err(NoShape::Endless);
                }
                self.inside.push(ty);
                let shape = self.named(item, &arguments);
                self.inside.pop();
                shape
            }
            Ty::Tuple(_) => Err(NoShape::Tuple),
            Ty::Function(_) => Err(NoShape::Function),
            Ty::Associated(_) => Err(NoShape::Associated),
            Ty::Error(_) | Ty::Row(_) | Ty::Effect(..) | Ty::Variable(_) => Err(NoShape::Broken),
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
        let source = Source::new(declared.signature, arguments);
        let mut shapes = Vec::new();
        for field in fields {
            let ty = Written::silent(*self.context, self.item, self.types, |written| {
                written.ty(field.ty, source)
            });
            let (name, shape) = (field.name, self.of(ty)?);
            shapes.push(FieldShape { name, shape });
        }
        Ok(Shape::Record(shapes))
    }

    /// What is not supported yet about a function inside of a value that foreign code gets. Such a
    /// function can only get values that were passed to the foreign code, because nothing checks
    /// what it is called with. The fields and variants of the types in the value are looked at too.
    pub(crate) fn function_inside(&mut self, ty: TyId) -> Option<NoShape> {
        self.visited.clear();
        self.functions_in(ty)
    }

    fn functions_in(&mut self, ty: TyId) -> Option<NoShape> {
        let content = self.types.get(ty).clone();
        if let Ty::Function(function) = &content {
            if let Some(problem) = problem_of_effects(self.types, function.row) {
                return Some(problem);
            }
            let types = &*self.types;
            let mut parameters = function.parameters.iter();
            let is_passed_on =
                parameters.all(|ty| matches!(types.get(*ty), Ty::Param(_) | Ty::Error(_)));
            if !is_passed_on {
                return Some(NoShape::NotChecked);
            }
            return self.functions_in(function.result);
        }
        // It is not known which type this is, so it can be a function.
        if let Ty::Associated(_) = &content {
            return Some(NoShape::Associated);
        }
        // A type that was looked at has no such function, or the search has ended. A type that
        // grows without end is reported elsewhere (TYP-32).
        if self.visited.contains(&ty) || self.visited.len() >= VISITS {
            return None;
        }
        self.visited.push(ty);
        let Ty::Named(item, arguments) = &content else {
            return content.parts().find_map(|part| self.functions_in(part));
        };
        self.functions_in_declared(*item, arguments)
    }

    /// Looks at the fields and variants of a type, with the arguments in the places of its type
    /// parameters. So an argument that the type does not use does not count.
    fn functions_in_declared(&mut self, item: ItemId, arguments: &[TyId]) -> Option<NoShape> {
        let Some(declared) = self.context.declared(item) else {
            // A type that is built in keeps its arguments.
            return arguments.iter().find_map(|part| self.functions_in(*part));
        };
        let written: Vec<TypeId> = match declared.definition {
            TypeDefinition::Record(fields) => fields.iter().map(|field| field.ty).collect(),
            TypeDefinition::Sum(variants) => {
                let payloads = variants.iter().map(|variant| &variant.payload);
                payloads.flat_map(types_in).collect()
            }
            TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => vec![*ty],
        };
        let source = Source::new(declared.signature, arguments);
        for ty in written {
            let ty = Written::silent(*self.context, self.item, self.types, |written| {
                written.ty(ty, source)
            });
            let found = self.functions_in(ty);
            if found.is_some() {
                return found;
            }
        }
        None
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

/// A function that foreign code calls can have no effects. Effects with a mistake were reported.
pub(crate) fn problem_of_effects(types: &Types, row: TyId) -> Option<NoShape> {
    let row = types.get(row);
    if matches!(row, Ty::Row(row) if row.effects.is_empty()) {
        return None;
    }
    if matches!(row, Ty::Error(_)) {
        return Some(NoShape::Broken);
    }
    Some(NoShape::Effects)
}
