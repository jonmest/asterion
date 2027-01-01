//! The flat layouts of records and tuples of scalar fields, and how their types are found.

use asterion_core::{Definition, Ty};
use asterion_span::ItemId;

use crate::context::Context;
use crate::problem::{Lowered, Problem};
use crate::statics;
use crate::types::TypeScope;

use super::layout::{Layout, position_layout};
use super::number_shape::NumberShape;

/// One field of a flat record or tuple.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FlatField {
    /// Where the first word of the field is, counted from zero.
    pub(crate) offset: u8,
    /// What the field is.
    pub(crate) layout: Layout,
}

/// What a flat value of two words is: a record, or a tuple of two numbers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FlatKey {
    /// A record of two numbers, by its declaration.
    Named(ItemId),
    /// A tuple of two numbers, by the codes of their kinds.
    Tuple {
        /// The kind of the first number.
        first: u8,
        /// The kind of the second number.
        second: u8,
    },
}

/// A record or tuple whose fields are numbers, side by side in words.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Flat {
    /// How many words it takes, from one to four.
    pub(crate) words: u8,
    /// The kind of number in each word.
    pub(crate) leaves: Box<[NumberShape]>,
    /// Where each field is and what it is.
    pub(crate) fields: Box<[FlatField]>,
    /// What a two-word flat value is.
    pub(crate) key: Option<FlatKey>,
}

impl Context<'_> {
    /// Refuses a concrete tuple of two numbers that comes from a tuple of a generic declaration
    /// after its type parameters took scalar shapes. Generic code over that parameter lays the
    /// tuple out as one word, so both sides have to see it as an object.
    pub(crate) fn disable_generic_tuples(&self, id: ItemId, arguments: &[Ty]) -> Lowered<()> {
        let declaration = self.declaration(id)?;
        if declaration.type_parameters.is_empty() || arguments.is_empty() {
            return Ok(());
        }
        let names = &declaration.type_parameters;
        let mut keys = Vec::new();
        match &declaration.definition {
            Definition::Record(fields) => {
                for field in fields {
                    self.walk_generic_tuple(&field.ty, names, arguments, &mut keys)?;
                }
            }
            Definition::Sum(variants) => {
                for variant in variants {
                    for field in &variant.fields {
                        self.walk_generic_tuple(&field.ty, names, arguments, &mut keys)?;
                    }
                }
            }
            Definition::Wrapper(inner) => {
                self.walk_generic_tuple(inner, names, arguments, &mut keys)?;
            }
        }
        for key in keys {
            if !self.disabled_flats.contains(&key) {
                return Err(Problem::DisabledFlat(Box::new(key)));
            }
        }
        Ok(())
    }

    /// Finds concrete two-word tuples inside a field type of a generic declaration.
    fn walk_generic_tuple(
        &self,
        ty: &Ty,
        names: &[String],
        arguments: &[Ty],
        keys: &mut Vec<FlatKey>,
    ) -> Lowered<()> {
        if let Ty::Tuple(parts) = ty
            && let [first_part, second_part] = &parts[..]
            && statics::has_parameter(ty)
        {
            let first = self.declared(first_part, names, arguments)?;
            let second = self.declared(second_part, names, arguments)?;
            let one = self.flat_scalar_named(&first, None, &mut Vec::new())?;
            let two = self.flat_scalar_named(&second, None, &mut Vec::new())?;
            if let (Some(one), Some(two)) = (one, two) {
                keys.push(FlatKey::Tuple {
                    first: shape_code(one),
                    second: shape_code(two),
                });
            }
        }
        match ty {
            Ty::Tuple(parts) | Ty::Row(parts) => {
                for part in parts {
                    self.walk_generic_tuple(part, names, arguments, keys)?;
                }
            }
            Ty::Array(element) => self.walk_generic_tuple(element, names, arguments, keys)?,
            Ty::Named {
                arguments: inside, ..
            }
            | Ty::Effect {
                arguments: inside, ..
            } => {
                for argument in inside {
                    self.walk_generic_tuple(argument, names, arguments, keys)?;
                }
            }
            Ty::Function {
                parameters,
                result,
                effects,
            } => {
                for parameter in parameters {
                    self.walk_generic_tuple(parameter, names, arguments, keys)?;
                }
                self.walk_generic_tuple(result, names, arguments, keys)?;
                self.walk_generic_tuple(effects, names, arguments, keys)?;
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Parameter(_)
            | Ty::Associated(_) => {}
        }
        Ok(())
    }

    /// The flat layout of a two-word record or tuple of numbers, or `None` for another type.
    pub(crate) fn flat_value(&self, ty: &Ty, scope: &TypeScope) -> Lowered<Option<Layout>> {
        match ty {
            Ty::Named { id, arguments, .. } => {
                let declaration = self.declaration(*id)?;
                match &declaration.definition {
                    Definition::Wrapper(inner) => {
                        let inner =
                            self.declared(inner, &declaration.type_parameters, arguments)?;
                        self.flat_value(&inner, scope)
                    }
                    Definition::Record(fields) if declaration.type_parameters.is_empty() => {
                        if fields.len() != 2 {
                            return Ok(None);
                        }
                        let mut types = Vec::with_capacity(2);
                        for field in fields {
                            types.push(self.declared(
                                &field.ty,
                                &declaration.type_parameters,
                                arguments,
                            )?);
                        }
                        self.flat_two(&types, FlatKey::Named(*id), scope)
                    }
                    Definition::Record(_) | Definition::Sum(_) => Ok(None),
                }
            }
            Ty::Tuple(parts) if parts.len() == 2 => {
                let [first_part, second_part] = &parts[..] else {
                    return Ok(None);
                };
                let Some(first) = self.flat_scalar_shape(first_part, scope)? else {
                    return Ok(None);
                };
                let Some(second) = self.flat_scalar_shape(second_part, scope)? else {
                    return Ok(None);
                };
                Ok(Some(flat_two_known(
                    first,
                    second,
                    FlatKey::Tuple {
                        first: shape_code(first),
                        second: shape_code(second),
                    },
                )))
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::Unit
            | Ty::Never
            | Ty::String
            | Ty::Array(_)
            | Ty::Parameter(_)
            | Ty::Associated(_)
            | Ty::Function { .. }
            | Ty::Tuple(_)
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(None),
        }
    }
}

impl Context<'_> {
    /// A flat layout of two scalar fields when both are numbers.
    fn flat_two(&self, types: &[Ty], key: FlatKey, scope: &TypeScope) -> Lowered<Option<Layout>> {
        let [first, second] = types else {
            return Ok(None);
        };
        let Some(one) = self.flat_scalar_shape(first, scope)? else {
            return Ok(None);
        };
        let Some(two) = self.flat_scalar_shape(second, scope)? else {
            return Ok(None);
        };
        Ok(Some(flat_two_known(one, two, key)))
    }

    /// A flat layout of a type with a scalar shape when its type parameter has that shape fixed.
    fn flat_scalar_shape(&self, ty: &Ty, scope: &TypeScope) -> Lowered<Option<NumberShape>> {
        self.flat_scalar_named(ty, Some(scope), &mut Vec::new())
    }

    /// The scalar shape of a number, also through opaque wrappers, and of a type parameter when
    /// its fixed layout is scalar.
    fn flat_scalar_named(
        &self,
        ty: &Ty,
        scope: Option<&TypeScope>,
        seen: &mut Vec<ItemId>,
    ) -> Lowered<Option<NumberShape>> {
        if let Some(shape) = flat_scalar(ty) {
            return Ok(Some(shape));
        }
        match ty {
            Ty::Parameter(_) | Ty::Associated(_) => {
                let Some(scope) = scope else {
                    return Ok(None);
                };
                Ok(match position_layout(ty, scope)? {
                    Layout::Scalar(shape) if flat_shape(shape) => Some(shape),
                    Layout::Scalar(_)
                    | Layout::Flat(_)
                    | Layout::Object { .. }
                    | Layout::Array { .. }
                    | Layout::Function { .. }
                    | Layout::NullableObject
                    | Layout::OptionObject
                    | Layout::DynamicOption
                    | Layout::Dynamic(_) => None,
                })
            }
            Ty::Named { id, arguments, .. } => {
                if seen.contains(id) {
                    return Ok(None);
                }
                let declaration = self.declaration(*id)?;
                let Definition::Wrapper(inner) = &declaration.definition else {
                    return Ok(None);
                };
                let inner = self.declared(inner, &declaration.type_parameters, arguments)?;
                seen.push(*id);
                let shape = self.flat_scalar_named(&inner, scope, seen)?;
                seen.pop();
                Ok(shape)
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Array(_)
            | Ty::Tuple(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(None),
        }
    }
}

/// A flat layout of those two scalar shapes.
fn flat_two_known(one: NumberShape, two: NumberShape, key: FlatKey) -> Layout {
    let leaves: Box<[NumberShape]> = vec![one, two].into();
    let fields = vec![
        FlatField {
            offset: 0,
            layout: Layout::Scalar(one),
        },
        FlatField {
            offset: 1,
            layout: Layout::Scalar(two),
        },
    ];
    Layout::Flat(Flat {
        words: 2,
        leaves,
        fields: fields.into(),
        key: Some(key),
    })
}

/// A number that stands for a kind of number in a flat key.
pub(crate) fn shape_code(shape: NumberShape) -> u8 {
    match shape {
        NumberShape::I8 => 0,
        NumberShape::I16 => 1,
        NumberShape::I32 => 2,
        NumberShape::I64 => 3,
        NumberShape::U8 => 4,
        NumberShape::U16 => 5,
        NumberShape::U32 => 6,
        NumberShape::U64 => 7,
        NumberShape::Usize => 8,
        NumberShape::F32 => 9,
        NumberShape::F64 => 10,
        NumberShape::Bool => 11,
        NumberShape::Char => 12,
        NumberShape::Unit => 13,
        NumberShape::Never => 14,
    }
}

/// The kind of number that a flat field is, for a field that is a scalar.
fn flat_scalar(ty: &Ty) -> Option<NumberShape> {
    let shape = NumberShape::of(ty)?;
    flat_shape(shape).then_some(shape)
}

/// Whether a shape can be one word of a flat value of two words.
fn flat_shape(shape: NumberShape) -> bool {
    !matches!(shape, NumberShape::Unit | NumberShape::Never)
}
