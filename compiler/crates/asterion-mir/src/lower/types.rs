//! The types of values, as far as the native target cares: whether they are objects.

use asterion_abi::NumberType;
use asterion_core::{Definition, Float, Integer, Number, Ty};

use crate::lower::context::Context;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Class, LocalId, TypeBit};

/// The type parameters of the function that is lowered.
#[derive(Debug, Clone, Default)]
pub(crate) struct TypeScope {
    /// Their names.
    pub(crate) names: Vec<String>,
    /// The local with the bits that say which of them stand for objects.
    pub(crate) bits: Option<LocalId>,
}

/// Replaces the type parameters with these names by these types.
pub(crate) fn substitute(ty: &Ty, names: &[String], arguments: &[Ty]) -> Ty {
    let all = |types: &[Ty]| -> Box<[Ty]> {
        let types = types.iter().map(|ty| substitute(ty, names, arguments));
        types.collect()
    };
    match ty {
        Ty::Parameter(name) => {
            let position = names.iter().position(|other| other == name);
            let argument = position.and_then(|position| arguments.get(position));
            argument.cloned().unwrap_or_else(|| ty.clone())
        }
        Ty::Named {
            id,
            name,
            arguments: inner,
        } => Ty::Named {
            id: *id,
            name: name.clone(),
            arguments: all(inner),
        },
        Ty::Array(element) => Ty::Array(Box::new(substitute(element, names, arguments))),
        Ty::Tuple(parts) => Ty::Tuple(all(parts)),
        Ty::Function {
            parameters,
            result,
            effects,
        } => Ty::Function {
            parameters: all(parameters),
            result: Box::new(substitute(result, names, arguments)),
            effects: Box::new(substitute(effects, names, arguments)),
        },
        Ty::Row(effects) => Ty::Row(all(effects)),
        Ty::Effect {
            id,
            name,
            arguments: inner,
        } => Ty::Effect {
            id: *id,
            name: name.clone(),
            arguments: all(inner),
        },
        Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Associated(_) => ty.clone(),
    }
}

impl Context<'_> {
    /// Whether values of a type are objects.
    pub(crate) fn class(&self, ty: &Ty, scope: &TypeScope) -> Lowered<Class> {
        match ty {
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::Unit
            | Ty::Never
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(Class::Number),
            Ty::String | Ty::Array(_) | Ty::Tuple(_) | Ty::Function { .. } => Ok(Class::Object),
            Ty::Named { id, arguments, .. } => {
                let declaration = self.declaration(*id)?;
                match &declaration.definition {
                    Definition::Record(_) | Definition::Sum(_) => Ok(Class::Object),
                    Definition::Wrapper(inner) => {
                        let inner = substitute(inner, &declaration.type_parameters, arguments);
                        self.class(&inner, scope)
                    }
                }
            }
            Ty::Parameter(name) => {
                let position = scope.names.iter().position(|other| other == name);
                match (position, scope.bits) {
                    (Some(position), Some(types)) => Ok(Class::Unknown {
                        types,
                        bit: u32::try_from(position).map_err(|_| Problem::Broken("too many"))?,
                    }),
                    (None, _) | (_, None) => Err(Problem::Broken("an unknown type parameter")),
                }
            }
            Ty::Associated(_) => Err(Problem::NotYet(Feature::AssociatedType)),
        }
    }

    /// Whether a type that a call passes for a type parameter stands for objects.
    pub(crate) fn type_bit(&self, ty: &Ty, scope: &TypeScope) -> Lowered<TypeBit> {
        Ok(match self.class(ty, scope)? {
            Class::Number => TypeBit::Number,
            Class::Object => TypeBit::Object,
            Class::Unknown { types, bit } => TypeBit::From { types, bit },
        })
    }
}

/// The runtime library's name for a type of numbers.
pub(crate) fn number_type(number: Number) -> NumberType {
    match number {
        Number::Integer(integer) => integer_type(integer),
        Number::Float(Float::F32) => NumberType::F32,
        Number::Float(Float::F64) => NumberType::F64,
    }
}

/// The runtime library's name for a type of whole numbers.
pub(crate) fn integer_type(integer: Integer) -> NumberType {
    match integer {
        Integer::I8 => NumberType::I8,
        Integer::I16 => NumberType::I16,
        Integer::I32 => NumberType::I32,
        Integer::I64 => NumberType::I64,
        Integer::U8 => NumberType::U8,
        Integer::U16 => NumberType::U16,
        Integer::U32 => NumberType::U32,
        Integer::U64 => NumberType::U64,
        Integer::Usize => NumberType::Usize,
    }
}

/// The type of numbers that a type is, if it is one.
pub(crate) fn number_of(ty: &Ty) -> Option<Number> {
    match ty {
        Ty::Integer(integer) => Some(Number::Integer(*integer)),
        Ty::Float(float) => Some(Number::Float(*float)),
        Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Parameter(_)
        | Ty::Named { .. }
        | Ty::Array(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function { .. }
        | Ty::Row(_)
        | Ty::Effect { .. } => None,
    }
}

/// The effects in a row, which has to be a `Row`, and its row variable, if it has one. A function
/// passes the handlers that it got to the functions that it calls, so the handlers for the effects
/// that a row variable stands for reach the code that performs them (EFF-08). This is right as long
/// as the program writes no handlers: a handler in a generic function must not catch an operation
/// that its row variable hides (EFF-30), so those handlers will have to be kept apart.
pub(crate) fn effects_of(row: &Ty) -> Lowered<&[Ty]> {
    match row {
        Ty::Row(effects) => Ok(effects),
        Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Parameter(_)
        | Ty::Named { .. }
        | Ty::Array(_)
        | Ty::Associated(_)
        | Ty::Tuple(_)
        | Ty::Function { .. }
        | Ty::Effect { .. } => Err(Problem::Broken("effects that are not a row")),
    }
}
