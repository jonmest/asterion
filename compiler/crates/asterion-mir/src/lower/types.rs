//! The types of values, as far as the native target cares: whether they are objects.

use std::convert::Infallible;

use asterion_abi::NumberType;
use asterion_core::{Associated, Definition, Fixed, Float, Integer, Number, Ty};

use crate::lower::context::Context;
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{Class, LocalId};
use crate::values::TypeBit;

/// The type parameters of the function that is lowered.
#[derive(Debug, Clone, Default)]
pub(crate) struct TypeScope {
    /// Their names, and the types that the evidence of their needs chooses.
    pub(crate) names: Names,
    /// The local with the bits that say which of them stand for objects: first one for each type
    /// parameter, then one for each chosen type in `names`.
    pub(crate) bits: Option<LocalId>,
    /// The local with the text of each type parameter whose text the function gets, for the keys
    /// of handlers.
    pub(crate) texts: Vec<TypeText>,
    /// The local with the text of the row that each row variable stands for, for the row
    /// variables whose text the function gets, after the texts.
    pub(crate) rows: Vec<TypeText>,
}

/// The local with the text of what a type parameter stands for.
#[derive(Debug, Clone)]
pub(crate) struct TypeText {
    /// The name of the type parameter.
    pub(crate) name: String,
    /// The local.
    pub(crate) local: LocalId,
}

impl TypeScope {
    /// The locals that a closure or a clause captures to have the same type parameters.
    pub(crate) fn captured(&self) -> Vec<LocalId> {
        let texts = self.texts.iter().chain(&self.rows).map(|text| text.local);
        self.bits.into_iter().chain(texts).collect()
    }
}

/// The types that the code of a function can ask about.
#[derive(Debug, Clone, Default)]
pub(crate) struct Names {
    /// The type parameters.
    pub(crate) parameters: Vec<String>,
    /// The types that the needs of the type parameters choose, such as `I.Item` (TYP-34).
    pub(crate) chosen: Vec<Associated>,
    /// The types that the bounds of the type parameters fix (TYP-34).
    pub(crate) fixed: Vec<Fixed>,
}

/// Replaces the type parameters with these names by these types.
pub(crate) fn substitute(ty: &Ty, names: &[String], arguments: &[Ty]) -> Ty {
    let mut leaf = |ty: &Ty| -> Result<Option<Ty>, Infallible> {
        let Ty::Parameter(name) = ty else {
            return Ok(None);
        };
        let position = names.iter().position(|other| other == name);
        Ok(position
            .and_then(|position| arguments.get(position))
            .cloned())
    };
    let Ok(found) = rebuild(ty, &mut leaf);
    found
}

/// A type with the chosen types that a bound fixes replaced by what it fixes them to.
pub(crate) fn fix(ty: &Ty, fixed: &[Fixed]) -> Ty {
    if fixed.is_empty() {
        return ty.clone();
    }
    let mut leaf = |ty: &Ty| -> Result<Option<Ty>, Infallible> {
        let Ty::Associated(chosen) = ty else {
            return Ok(None);
        };
        let found = fixed.iter().find(|other| same_type(&other.of, chosen));
        Ok(found.map(|found| found.ty.clone()))
    };
    let Ok(found) = rebuild(ty, &mut leaf);
    found
}

/// A type with every type parameter and every chosen type that `leaf` gives something for
/// replaced. `leaf` is asked about the parts that have no parts of their own to replace first.
pub(crate) fn rebuild<E>(
    ty: &Ty,
    leaf: &mut impl FnMut(&Ty) -> Result<Option<Ty>, E>,
) -> Result<Ty, E> {
    let mut all = |types: &[Ty]| -> Result<Box<[Ty]>, E> {
        types.iter().map(|ty| rebuild(ty, leaf)).collect()
    };
    Ok(match ty {
        Ty::Parameter(_) | Ty::Associated(_) => match leaf(ty)? {
            Some(found) => found,
            None => ty.clone(),
        },
        Ty::Named {
            id,
            name,
            arguments: inner,
        } => Ty::Named {
            id: *id,
            name: name.clone(),
            arguments: all(inner)?,
        },
        Ty::Array(element) => Ty::Array(Box::new(rebuild(element, leaf)?)),
        Ty::Tuple(parts) => Ty::Tuple(all(parts)?),
        Ty::Function {
            parameters,
            result,
            effects,
        } => Ty::Function {
            parameters: all(parameters)?,
            result: Box::new(rebuild(result, leaf)?),
            effects: Box::new(rebuild(effects, leaf)?),
        },
        Ty::Row(effects) => Ty::Row(all(effects)?),
        Ty::Effect {
            id,
            name,
            arguments: inner,
        } => Ty::Effect {
            id: *id,
            name: name.clone(),
            arguments: all(inner)?,
        },
        Ty::Integer(_) | Ty::Float(_) | Ty::Char | Ty::Bool | Ty::String | Ty::Unit | Ty::Never => {
            ty.clone()
        }
    })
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
                        let inner =
                            self.declared(inner, &declaration.type_parameters, arguments)?;
                        self.class(&inner, scope)
                    }
                }
            }
            Ty::Parameter(name) => {
                let position = scope
                    .names
                    .parameters
                    .iter()
                    .position(|other| other == name);
                match (position, scope.bits) {
                    (Some(position), Some(types)) => Ok(Class::Unknown {
                        types,
                        bit: u32::try_from(position).map_err(|_| Problem::Broken("too many"))?,
                    }),
                    (None, _) | (_, None) => Err(Problem::Broken("an unknown type parameter")),
                }
            }
            Ty::Associated(chosen) => {
                let position = scope
                    .names
                    .chosen
                    .iter()
                    .position(|other| same_type(other, chosen));
                match (position, scope.bits) {
                    (Some(position), Some(types)) => {
                        let position = scope.names.parameters.len() + position;
                        let bit = u32::try_from(position).map_err(|_| Problem::Broken("many"))?;
                        Ok(Class::Unknown { types, bit })
                    }
                    (None, _) | (_, None) => Err(Problem::NotYet(Feature::AssociatedType)),
                }
            }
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

/// Whether two ways to write a chosen type are the same: the same type parameter, the same trait
/// that declares it, and the same name. The traits on the way from a need to that trait can differ.
pub(crate) fn same_type(left: &Associated, right: &Associated) -> bool {
    left.of == right.of && left.name == right.name && left.path.last() == right.path.last()
}
