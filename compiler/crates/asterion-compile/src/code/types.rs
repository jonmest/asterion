//! Types.

use asterion_check::{Ty, TyId};
use asterion_core::Integer;
use asterion_resolve::Primitive;

use crate::code::lowering::Code;

impl Code<'_> {
    /// The same type in Core, if it is there already.
    pub(crate) fn core_type(&self, ty: TyId) -> Option<asterion_core::Ty> {
        match self.checked.types.get(ty) {
            Ty::Primitive(primitive) => core_primitive(*primitive),
            Ty::Named(id, arguments) => Some(asterion_core::Ty::Named {
                id: *id,
                name: self.project.text(id.name),
                arguments: self.core_types(arguments)?,
            }),
            Ty::Param(parameter) => {
                let generic = self.signature.generics.get(parameter.position())?;
                let name = self.project.text(generic.name);
                Some(asterion_core::Ty::Parameter(name))
            }
            Ty::Tuple(parts) => self.core_types(parts).map(asterion_core::Ty::Tuple),
            Ty::Function(function) => Some(asterion_core::Ty::Function {
                parameters: self.core_types(&function.parameters)?,
                result: Box::new(self.core_type(function.result)?),
                effects: Box::new(self.core_type(function.row)?),
            }),
            Ty::Row(row) => self.core_types(&row.effects).map(asterion_core::Ty::Row),
            Ty::Effect(id, arguments) => Some(asterion_core::Ty::Effect {
                id: *id,
                name: self.project.text(id.name),
                arguments: self.core_types(arguments)?,
            }),
            Ty::Error(_) | Ty::Variable(_) => None,
        }
    }

    pub(crate) fn core_types(&self, types: &[TyId]) -> Option<Box<[asterion_core::Ty]>> {
        types.iter().map(|ty| self.core_type(*ty)).collect()
    }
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
        | Primitive::Usize
        | Primitive::F32
        | Primitive::F64
        | Primitive::Char => integer(primitive).map(asterion_core::Ty::Integer),
    }
}

/// The same type for whole numbers in Core.
pub(crate) fn integer(primitive: Primitive) -> Option<Integer> {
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
