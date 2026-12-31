//! What a value that crosses to foreign code and back has to look like (FFI-23).

use asterion_resolve::{ParamId, Payload, Primitive, Signature, TypeDefinition, TypeId, Variant};
use asterion_span::{ItemId, Symbol};
use asterion_spec::SpecRule;

use crate::context::Context;
use crate::types::ty::{Function, Ty, TyId, Types};
use crate::types::written;
use crate::types::written::{Source, Written};

/// What a value that crosses to foreign code has to be. The program checks a value that comes from
/// there while it runs, because the compiler cannot look into foreign code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// `Unit`, `Bool`, `Char`, `String`, or a number.
    Primitive(Primitive),
    /// An array of values with this shape.
    Array(Box<Shape>),
    /// A tuple, which is an array of this length in JavaScript.
    Tuple(Vec<Shape>),
    /// A record with these fields.
    Record(Vec<FieldShape>),
    /// `Option`: `None` is `null` or `undefined` in JavaScript, and `Some(x)` is `x`.
    Option(Box<Shape>),
    /// A type with variants, which is an object with the name of the variant in `tag`.
    Variants(Variants),
    /// A function.
    Function(Box<FunctionShape>),
    /// A type that contains itself: its place in [`ForeignShapes::defined`](crate::ForeignShapes).
    Defined(usize),
    /// A type parameter. Foreign code only passes on the values that it got for it, so there is
    /// nothing to check.
    Unchecked,
}

/// A field of a record or of a variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldShape {
    /// Its name. Fields without a name are called `_0`, `_1`, and so on.
    pub name: Symbol,
    /// What its value has to look like.
    pub shape: Shape,
}

/// The variants of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variants {
    /// The name of the type, for messages.
    pub name: Symbol,
    /// Its variants, in the order of the declaration.
    pub variants: Vec<VariantShape>,
}

/// A variant of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantShape {
    /// Its name, which is the `tag` in JavaScript.
    pub name: Symbol,
    /// Its fields.
    pub fields: Vec<FieldShape>,
}

/// A function that crosses to foreign code or comes from there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionShape {
    /// Its parameters.
    pub parameters: Vec<Shape>,
    /// Its result.
    pub result: Shape,
}

/// Where a value goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    /// From foreign code to the program. The value is checked.
    In,
    /// From the program to foreign code.
    Out,
}

impl Way {
    fn back(self) -> Self {
        match self {
            Self::In => Self::Out,
            Self::Out => Self::In,
        }
    }
}

/// A type whose values cannot cross to foreign code, or not yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoShape {
    Never,
    /// Only the module of an `opaque` type creates its values (MOD-14).
    Opaque,
    /// A type that a trait chooses, as `T.Item`.
    Associated,
    /// A function that foreign code calls waits (FFI-27).
    Waits,
    /// A function that foreign code calls has an effect that the function from foreign code that
    /// gets it does not have (FFI-27).
    NotInRow,
    /// A function from foreign code has effects other than `IO` (FFI-22).
    ForeignEffects,
    /// `Option[Unit]` or `Option[Option[T]]`, where `null` would stand for two values.
    Ambiguous,
    /// A type parameter that foreign code gets no value of.
    NotGiven,
    /// The type has a mistake, which is reported there.
    Broken,
}

impl NoShape {
    /// The rule that it breaks.
    pub(crate) fn rule(self) -> SpecRule {
        match self {
            Self::Waits | Self::NotInRow => SpecRule::FFI_27,
            Self::ForeignEffects
            | Self::Never
            | Self::Opaque
            | Self::Associated
            | Self::Ambiguous
            | Self::NotGiven
            | Self::Broken => SpecRule::FFI_23,
        }
    }

    /// The message about it. `None` if nothing is to report.
    pub(crate) fn message(self) -> Option<String> {
        let message = match self {
            Self::NotGiven => {
                "this type parameter has to be in the type of a parameter as well, because foreign \
                 code cannot make a value of a type that it was not given"
            }
            Self::ForeignEffects => "a function from foreign code can have only the effect `IO`",
            Self::Ambiguous => {
                "this `Option` cannot come from foreign code, where `None`, `Some(())`, and \
                 `Some(None)` are all `null` or `undefined`"
            }
            Self::Never => "values of the type `Never` from foreign code are",
            Self::Associated => "types that a trait chooses in foreign functions are",
            Self::Opaque => "`opaque` types from foreign code are",
            Self::Waits => {
                "foreign code cannot call a function that waits, because it needs the result at \
                 once; leave `Async` out of this function"
            }
            Self::NotInRow => {
                "foreign code can call this function, so the function that it is passed to needs \
                 every effect of it after its own `does`"
            }
            Self::Broken => return None,
        };
        let finished = matches!(
            self,
            Self::NotGiven | Self::ForeignEffects | Self::Ambiguous | Self::Waits | Self::NotInRow
        );
        Some(if finished {
            message.to_owned()
        } else {
            written::not_supported(message)
        })
    }
}

/// A type that is looked at in one way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Visit {
    ty: TyId,
    way: Way,
}

/// A type that contains itself, and its shape once it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Definition {
    visit: Visit,
    pub(crate) shape: Option<Shape>,
}

/// Finds the shape of a type.
pub(crate) struct Shapes<'program, 'state> {
    pub(crate) context: &'state Context<'program>,
    pub(crate) types: &'state mut Types,
    /// The declaration with the foreign function.
    pub(crate) item: ItemId,
    /// The records and types with variants around the type that is looked at.
    pub(crate) inside: Vec<Visit>,
    /// The types that contain themselves.
    pub(crate) defined: Vec<Definition>,
    /// The types in which type parameters were looked for, in the value that is looked at now.
    pub(crate) visited: Vec<TyId>,
    /// The type parameters that foreign code gets values of. Only these can come back from it
    /// (FFI-23).
    pub(crate) given: Vec<ParamId>,
    /// The row of the function from foreign code that gets the functions that are looked at now:
    /// the foreign function itself, or a function that came from foreign code. A function that goes
    /// to foreign code can only have these effects (FFI-27).
    pub(crate) allowed: TyId,
    /// The effects of the functions that go to foreign code with the foreign function itself, other
    /// than `IO`. They are allowed in its row (FFI-22).
    pub(crate) passed: Vec<ItemId>,
}

impl<'program, 'state> Shapes<'program, 'state> {
    /// For a foreign function with these types of parameters and this row.
    pub(crate) fn new(
        context: &'state Context<'program>,
        types: &'state mut Types,
        item: ItemId,
        parameters: &[TyId],
        row: TyId,
    ) -> Self {
        let mut shapes = Self {
            context,
            types,
            item,
            inside: Vec::new(),
            defined: Vec::new(),
            visited: Vec::new(),
            given: Vec::new(),
            allowed: row,
            passed: Vec::new(),
        };
        // A function gives its result only if foreign code can call it, which can need a value
        // that another parameter gives. So the parameters are read until nothing is added.
        loop {
            let before = shapes.given.len();
            for parameter in parameters {
                shapes.visited.clear();
                shapes.give(*parameter);
            }
            if shapes.given.len() == before {
                break;
            }
        }
        shapes.visited.clear();
        shapes
    }

    /// Notes the type parameters that foreign code gets values of when it gets a value of the type
    /// `ty`: those of its parts, and of the results of the functions in it that it can call.
    fn give(&mut self, ty: TyId) {
        if self.visited.contains(&ty) || self.visited.len() >= VISITS {
            return;
        }
        self.visited.push(ty);
        let content = self.types.get(ty).clone();
        let declared = match &content {
            Ty::Param(id) => {
                if !self.given.contains(id) {
                    self.given.push(*id);
                }
                return;
            }
            Ty::Function(function) => {
                let mut parameters = function.parameters.iter();
                if parameters.all(|parameter| self.can_make(*parameter)) {
                    self.give(function.result);
                }
                return;
            }
            // A value of `T.Item` is not one of `T`.
            Ty::Associated(_) => return,
            Ty::Named(item, arguments) => self.declared_types(*item, arguments),
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Tuple(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => None,
        };
        let parts = declared.unwrap_or_else(|| content.parts().collect());
        for part in parts {
            self.give(part);
        }
    }

    /// Whether foreign code can have a value of the type `ty` without making up a value of a type
    /// parameter.
    fn can_make(&self, ty: TyId) -> bool {
        let content = self.types.get(ty);
        if let Ty::Param(id) = content {
            return self.given.contains(id);
        }
        content.parts().all(|part| self.can_make(part))
    }

    /// The types of the fields and variants of a type, with the arguments in the places of its type
    /// parameters. `None` for a type that is built in.
    fn declared_types(&mut self, item: ItemId, arguments: &[TyId]) -> Option<Vec<TyId>> {
        let declared = self.context.declared(item)?;
        let written: Vec<TypeId> = match declared.definition {
            TypeDefinition::Record(fields) => fields.iter().map(|field| field.ty).collect(),
            TypeDefinition::Sum(variants) => {
                let payloads = variants.iter().map(|variant| &variant.payload);
                payloads.flat_map(types_in).collect()
            }
            TypeDefinition::Alias(ty) | TypeDefinition::Wrapper(ty) => vec![*ty],
        };
        let types = written
            .into_iter()
            .map(|ty| self.written(declared.signature, arguments, ty));
        Some(types.collect())
    }

    /// A type in the declaration of a type, with the arguments in the places of its parameters.
    fn written(&mut self, signature: &Signature, arguments: &[TyId], ty: TypeId) -> TyId {
        let source = Source::new(signature, arguments);
        Written::silent(*self.context, self.item, self.types, |written| {
            written.ty(ty, source)
        })
    }
}

/// How many records and types with variants can be inside of each other. A type that grows without
/// end, which is reported elsewhere (TYP-32), stops here.
const DEPTH: usize = 64;

/// How many types are looked at for type parameters in one value.
const VISITS: usize = 1024;

impl Shapes<'_, '_> {
    /// The shape of a value of the type `ty` that goes this way.
    pub(crate) fn of(&mut self, ty: TyId, way: Way) -> Result<Shape, NoShape> {
        match self.types.get(ty).clone() {
            Ty::Primitive(Primitive::Never) if way == Way::In => Err(NoShape::Never),
            Ty::Primitive(Primitive::Never) => Ok(Shape::Unchecked),
            Ty::Primitive(primitive) => Ok(Shape::Primitive(primitive)),
            Ty::Array(element) => Ok(Shape::Array(Box::new(self.of(element, way)?))),
            Ty::Tuple(parts) => {
                let parts = parts.iter().map(|part| self.of(*part, way));
                Ok(Shape::Tuple(parts.collect::<Result<_, _>>()?))
            }
            Ty::Param(id) if way == Way::Out || self.given.contains(&id) => Ok(Shape::Unchecked),
            Ty::Param(_) => Err(NoShape::NotGiven),
            Ty::Named(item, arguments) => self.once(Visit { ty, way }, item, &arguments),
            Ty::Function(function) => self.function(&function, way),
            Ty::Associated(_) => Err(NoShape::Associated),
            Ty::Error(_) | Ty::Row(_) | Ty::Effect(..) | Ty::Shared(_) | Ty::Variable(_) => {
                Err(NoShape::Broken)
            }
        }
    }

    /// The shape of a named type. A type that contains itself is looked at once, and gets a place
    /// in [`Self::defined`].
    fn once(&mut self, visit: Visit, item: ItemId, arguments: &[TyId]) -> Result<Shape, NoShape> {
        let mut defined = self.defined.iter();
        if let Some(place) = defined.position(|definition| definition.visit == visit) {
            return Ok(Shape::Defined(place));
        }
        if self.inside.contains(&visit) {
            self.defined.push(Definition { visit, shape: None });
            return Ok(Shape::Defined(self.defined.len() - 1));
        }
        if self.inside.len() >= DEPTH {
            return Err(NoShape::Broken);
        }
        self.inside.push(visit);
        let shape = self.named(item, arguments, visit.way);
        self.inside.pop();
        let shape = shape?;
        let mut defined = self.defined.iter_mut().enumerate();
        let Some((place, definition)) = defined.find(|(_, found)| found.visit == visit) else {
            return Ok(shape);
        };
        definition.shape = Some(shape);
        Ok(Shape::Defined(place))
    }

    fn named(&mut self, item: ItemId, arguments: &[TyId], way: Way) -> Result<Shape, NoShape> {
        let Some(declared) = self.context.declared(item) else {
            return Err(NoShape::Broken);
        };
        // The program can show foreign code what an `opaque` type consists of, but foreign code
        // cannot make one.
        if way == Way::In && !self.context.is_open(item, self.item) {
            return Err(NoShape::Opaque);
        }
        match declared.definition {
            TypeDefinition::Record(fields) => {
                let fields = fields.iter().map(|field| (field.name, field.ty));
                let source = Source::new(declared.signature, arguments);
                Ok(Shape::Record(self.fields(source, fields, way)?))
            }
            TypeDefinition::Sum(_) if self.context.option() == Some(item) => {
                self.option(arguments, way)
            }
            TypeDefinition::Sum(variants) => {
                let source = Source::new(declared.signature, arguments);
                let mut shapes = Vec::new();
                for variant in variants {
                    let fields = self.fields(source, self.named_types(variant), way)?;
                    let name = variant.name;
                    shapes.push(VariantShape { name, fields });
                }
                let name = item.name;
                Ok(Shape::Variants(Variants {
                    name,
                    variants: shapes,
                }))
            }
            TypeDefinition::Wrapper(_) if way == Way::In => Err(NoShape::Opaque),
            TypeDefinition::Wrapper(inside) => {
                let inside = self.written(declared.signature, arguments, *inside);
                self.of(inside, way)
            }
            // A name for another type was replaced by that type.
            TypeDefinition::Alias(_) => Err(NoShape::Broken),
        }
    }

    fn fields(
        &mut self,
        source: Source<'_>,
        fields: impl IntoIterator<Item = (Symbol, TypeId)>,
        way: Way,
    ) -> Result<Vec<FieldShape>, NoShape> {
        let mut shapes = Vec::new();
        for (name, ty) in fields {
            let ty = Written::silent(*self.context, self.item, self.types, |written| {
                written.ty(ty, source)
            });
            let shape = self.of(ty, way)?;
            shapes.push(FieldShape { name, shape });
        }
        Ok(shapes)
    }

    /// `None` is `null` or `undefined`, and `Some(x)` is `x`. So the value inside cannot be one
    /// of these.
    fn option(&mut self, arguments: &[TyId], way: Way) -> Result<Shape, NoShape> {
        let Some(inside) = arguments.first() else {
            return Err(NoShape::Broken);
        };
        let inside = self.of(*inside, way)?;
        if matches!(inside, Shape::Option(_) | Shape::Primitive(Primitive::Unit)) {
            return Err(NoShape::Ambiguous);
        }
        Ok(Shape::Option(Box::new(inside)))
    }

    /// A function that foreign code calls gets its values from there, and one from foreign code
    /// gets them from the program.
    fn function(&mut self, function: &Function, way: Way) -> Result<Shape, NoShape> {
        let problem = match way {
            Way::Out => self.problem_of_effects(function.row),
            Way::In => self.problem_of_foreign_effects(function.row),
        };
        if let Some(problem) = problem {
            return Err(problem);
        }
        // Foreign code calls a function that it gets from this one with the handlers of this call.
        let allowed = self.allowed;
        if way == Way::In {
            self.allowed = function.row;
        }
        let parameters = self.parameters(&function.parameters, way.back());
        self.allowed = allowed;
        let parameters = parameters?;
        let result = self.of(function.result, way)?;
        Ok(Shape::Function(Box::new(FunctionShape {
            parameters,
            result,
        })))
    }

    fn parameters(&mut self, parameters: &[TyId], way: Way) -> Result<Vec<Shape>, NoShape> {
        let parameters = parameters.iter().map(|parameter| self.of(*parameter, way));
        parameters.collect()
    }

    /// The names and types of the fields of a variant. Fields without a name are called `_0`, `_1`,
    /// and so on, as in JavaScript.
    fn named_types(&self, variant: &Variant) -> Vec<(Symbol, TypeId)> {
        match &variant.payload {
            Payload::Nothing => Vec::new(),
            Payload::Positional(types) => {
                let symbols = &self.context.program().symbols;
                let names =
                    (0..types.len()).map(|position| symbols.intern(&format!("_{position}")));
                names.zip(types.iter().copied()).collect()
            }
            Payload::Labeled(fields) => fields.iter().map(|field| (field.name, field.ty)).collect(),
        }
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
