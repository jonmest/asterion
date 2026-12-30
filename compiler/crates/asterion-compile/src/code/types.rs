//! Types.

use asterion_check::{
    Associated, Called, Context, Evidence, Need, Shape, Ty, TyId, Types, Variants,
};
use asterion_core::{FieldShape, Float, Integer, Number, Used};
use asterion_resolve::{Generic, Primitive};
use asterion_span::{ItemId, Symbol};

use crate::project::Project;

/// What types and evidence refer to in a declaration.
pub(crate) struct Translation<'code, 'program> {
    pub(crate) project: &'code Project<'code>,
    pub(crate) context: &'code Context<'program>,
    /// The type parameters of the declaration.
    pub(crate) generics: &'code [Generic],
    /// What they have to implement.
    pub(crate) needs: &'code [Need],
    pub(crate) types: &'code Types,
}

impl Translation<'_, '_> {
    /// The same type in Core, if it is there already.
    pub(crate) fn ty(&self, ty: TyId) -> Option<asterion_core::Ty> {
        match self.types.get(ty) {
            Ty::Primitive(primitive) => core_primitive(*primitive),
            Ty::Named(id, arguments) => Some(asterion_core::Ty::Named {
                id: *id,
                name: self.project.text(id.name),
                arguments: self.all(arguments)?,
            }),
            Ty::Param(parameter) => {
                let generic = self.generics.get(parameter.position())?;
                let name = self.project.text(generic.name);
                Some(asterion_core::Ty::Parameter(name))
            }
            Ty::Array(element) => {
                let element = self.ty(*element)?;
                Some(asterion_core::Ty::Array(Box::new(element)))
            }
            Ty::Associated(ty) => self.associated(*ty).map(asterion_core::Ty::Associated),
            Ty::Tuple(parts) => self.all(parts).map(asterion_core::Ty::Tuple),
            Ty::Function(function) => Some(asterion_core::Ty::Function {
                parameters: self.all(&function.parameters)?,
                result: Box::new(self.ty(function.result)?),
                effects: Box::new(self.ty(function.row)?),
            }),
            Ty::Row(row) => self.all(&row.effects).map(asterion_core::Ty::Row),
            Ty::Effect(id, arguments) => Some(asterion_core::Ty::Effect {
                id: *id,
                name: self.project.text(id.name),
                arguments: self.all(arguments)?,
            }),
            Ty::Error(_) | Ty::Shared(_) | Ty::Variable(_) => None,
        }
    }

    // [TYP-34]
    pub(crate) fn associated(&self, ty: Associated) -> Option<asterion_core::Associated> {
        let Ty::Param(parameter) = *self.types.get(ty.of) else {
            return None;
        };
        let position = parameter.position();
        let mut needs = self.needs.iter().filter(|need| need.parameter == position);
        let path = needs.find_map(|need| asterion_check::path(vec![need.of], ty.by, self.context));
        Some(asterion_core::Associated {
            of: self.project.text(self.generics.get(position)?.name),
            path: path?,
            name: self.project.text(ty.name),
        })
    }

    pub(crate) fn all(&self, types: &[TyId]) -> Option<Box<[asterion_core::Ty]>> {
        types.iter().map(|ty| self.ty(*ty)).collect()
    }

    /// How a type implements a trait, in Core.
    pub(crate) fn evidence(&self, evidence: &Evidence) -> Option<asterion_core::Evidence> {
        match evidence {
            Evidence::Parameter { parameter, path } => {
                self.evidence_of_parameter(parameter.position(), path)
            }
            Evidence::Implementation {
                item,
                arguments,
                evidence,
            } => Some(asterion_core::Evidence::Implementation {
                id: *item,
                types: self.all(arguments)?,
                evidence: self.all_evidence(evidence)?,
            }),
            Evidence::Error => None,
        }
    }

    pub(crate) fn all_evidence(&self, all: &[Evidence]) -> Option<Box<[asterion_core::Evidence]>> {
        all.iter().map(|evidence| self.evidence(evidence)).collect()
    }

    /// A function that is called, in Core.
    pub(crate) fn called(&self, called: &Called) -> Option<Used> {
        let member = called.member.map(|name| self.project.text(name));
        Some(Used {
            function: called.item,
            types: self.all(&called.arguments)?,
            evidence: self.all_evidence(&called.evidence)?,
            member,
        })
    }

    /// `path` starts with a bound of the type parameter. In an implementation, the trait can promise
    /// more than this bound asks for, so a need can be further away.
    fn evidence_of_parameter(
        &self,
        parameter: usize,
        path: &[ItemId],
    ) -> Option<asterion_core::Evidence> {
        let (bound, others) = path.split_first()?;
        let mut needs = self.needs.iter().enumerate();
        needs.find_map(|(position, need)| {
            if need.parameter != parameter {
                return None;
            }
            let before = asterion_check::path(vec![need.of], *bound, self.context)?;
            let path = before.iter().skip(1).chain(others);
            Some(asterion_core::Evidence::Parameter {
                position,
                path: path.copied().collect(),
            })
        })
    }
}

/// What a value from foreign code has to look like, in Core. A type that cannot come from there
/// was reported by the checker, and nothing is checked for it.
pub(crate) fn shape(shape: &Shape, text: &dyn Fn(Symbol) -> String) -> asterion_core::Shape {
    use asterion_core::Shape as Core;
    let all = |shapes: &[Shape]| {
        shapes
            .iter()
            .map(|shape| self::shape(shape, text))
            .collect()
    };
    match shape {
        Shape::Primitive(primitive) => match core_primitive(*primitive) {
            Some(asterion_core::Ty::Integer(ty)) => Core::Integer(ty),
            Some(asterion_core::Ty::Float(ty)) => Core::Float(ty),
            Some(asterion_core::Ty::Bool) => Core::Bool,
            Some(asterion_core::Ty::Char) => Core::Char,
            Some(asterion_core::Ty::String) => Core::String,
            Some(asterion_core::Ty::Unit) => Core::Unit,
            _ => Core::Unchecked,
        },
        Shape::Array(element) => Core::Array(Box::new(self::shape(element, text))),
        Shape::Tuple(parts) => Core::Tuple(all(parts)),
        Shape::Record(all_fields) => Core::Record(fields(all_fields, text)),
        Shape::Option(inside) => Core::Option(Box::new(self::shape(inside, text))),
        Shape::Variants(Variants { name, variants }) => {
            let variants = variants.iter().map(|variant| asterion_core::VariantShape {
                name: text(variant.name),
                fields: fields(&variant.fields, text),
            });
            Core::Variants(Box::new(asterion_core::Variants {
                name: text(*name),
                variants: variants.collect(),
            }))
        }
        Shape::Function(function) => Core::Function(Box::new(asterion_core::FunctionShape {
            parameters: all(&function.parameters),
            result: self::shape(&function.result, text),
        })),
        Shape::Defined(place) => Core::Defined(*place),
        Shape::Unchecked => Core::Unchecked,
    }
}

fn fields(
    fields: &[asterion_check::FieldShape],
    text: &dyn Fn(Symbol) -> String,
) -> Box<[FieldShape]> {
    let fields = fields.iter().map(|field| FieldShape {
        name: text(field.name),
        shape: shape(&field.shape, text),
    });
    fields.collect()
}

fn core_primitive(primitive: Primitive) -> Option<asterion_core::Ty> {
    match primitive {
        Primitive::Bool => Some(asterion_core::Ty::Bool),
        Primitive::String => Some(asterion_core::Ty::String),
        Primitive::Unit => Some(asterion_core::Ty::Unit),
        Primitive::Never => Some(asterion_core::Ty::Never),
        Primitive::I8
        | Primitive::I16
        | Primitive::I32
        | Primitive::I64
        | Primitive::U8
        | Primitive::U16
        | Primitive::U32
        | Primitive::U64
        | Primitive::Usize => integer(primitive).map(asterion_core::Ty::Integer),
        Primitive::F32 => Some(asterion_core::Ty::Float(Float::F32)),
        Primitive::F64 => Some(asterion_core::Ty::Float(Float::F64)),
        Primitive::Char => Some(asterion_core::Ty::Char),
    }
}

/// The same type for calculations in Core.
pub(crate) fn number(primitive: Primitive) -> Option<Number> {
    if let Some(asterion_core::Ty::Float(ty)) = core_primitive(primitive) {
        return Some(Number::Float(ty));
    }
    integer(primitive).map(Number::Integer)
}

/// The same type for whole numbers in Core.
fn integer(primitive: Primitive) -> Option<Integer> {
    match primitive {
        Primitive::I8 => Some(Integer::I8),
        Primitive::I16 => Some(Integer::I16),
        Primitive::I32 => Some(Integer::I32),
        Primitive::I64 => Some(Integer::I64),
        Primitive::U8 => Some(Integer::U8),
        Primitive::U16 => Some(Integer::U16),
        Primitive::U32 => Some(Integer::U32),
        Primitive::U64 => Some(Integer::U64),
        Primitive::Usize => Some(Integer::Usize),
        Primitive::F32
        | Primitive::F64
        | Primitive::Bool
        | Primitive::Char
        | Primitive::String
        | Primitive::Unit
        | Primitive::Never => None,
    }
}
