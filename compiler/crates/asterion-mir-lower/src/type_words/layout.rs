//! How the values of a type lie in memory: as one number, as an object, or flat in words.

use asterion_core::{Definition, Ty};
use asterion_mir::{Class, TypeBit};

use crate::context::Context;
use crate::problem::{Feature, Lowered, Problem};
use crate::types::{self, TypeScope};

use super::flat::Flat;
use super::number_shape::NumberShape;

pub use super::flat::FlatKey;

/// How a type's values are represented.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Layout {
    /// One number, with the kind of number that it is.
    Scalar(NumberShape),
    /// A flat record or tuple of one to four words.
    Flat(Flat),
    /// The address of an object.
    Object {
        /// Whether something in it is closed when nobody has it any more.
        closes: bool,
    },
    /// The address of an array, with the layout of its elements.
    Array {
        /// The layout of one element.
        element: Box<Layout>,
        /// Whether something in the elements is closed when nobody has it any more.
        closes: bool,
    },
    /// A function as a value, which is an object.
    Function {
        /// Whether something in it can be closed.
        closes: bool,
    },
    /// An optional object: the payload pointer, or zero when there is none.
    NullableObject,
    /// An `Option` that stays an object of its own, because its payload is not a non-null object.
    /// It is never zero, but another `Option` around it stays an object too.
    OptionObject,
    /// An optional object whose payload is a type parameter: at run time it is the pointer or
    /// zero when the type parameter stands for a non-null object, and an object otherwise.
    DynamicOption,
    /// A class that is known only at run time.
    Dynamic(TypeBit),
}

impl Layout {
    /// How many words the value takes.
    pub(crate) fn words(&self) -> u8 {
        match self {
            Layout::Flat(flat) => flat.words,
            Layout::Scalar(_)
            | Layout::Object { .. }
            | Layout::Array { .. }
            | Layout::Function { .. }
            | Layout::NullableObject
            | Layout::OptionObject
            | Layout::DynamicOption
            | Layout::Dynamic(_) => 1,
        }
    }

    /// The class of a local that holds a value of this layout.
    pub(crate) fn class(&self) -> Class {
        match self {
            Layout::Scalar(_) | Layout::Flat(_) => Class::Number,
            Layout::Dynamic(bit) => bit_class(*bit),
            Layout::Object { .. }
            | Layout::Array { .. }
            | Layout::Function { .. }
            | Layout::NullableObject
            | Layout::OptionObject
            | Layout::DynamicOption => Class::Object,
        }
    }

    /// The bits that a word about types has for this layout.
    pub(crate) fn type_bit(&self) -> TypeBit {
        match self {
            Layout::Scalar(_) | Layout::Flat(_) => TypeBit::Number,
            Layout::Dynamic(bit) => *bit,
            Layout::Object { closes }
            | Layout::Array { closes, .. }
            | Layout::Function { closes } => {
                if *closes {
                    TypeBit::Closing
                } else {
                    TypeBit::Object
                }
            }
            // An optional object can be zero, and another `Option` around it must stay a regular
            // object, also when it may close.
            Layout::NullableObject | Layout::OptionObject | Layout::DynamicOption => {
                TypeBit::Nullable
            }
        }
    }

    /// Whether the layout has a class that is known only at run time.
    pub(crate) fn is_dynamic(&self) -> bool {
        match self {
            Layout::Dynamic(_) | Layout::DynamicOption => true,
            Layout::Array { element, .. } => element.is_dynamic(),
            Layout::Scalar(_)
            | Layout::Flat(_)
            | Layout::Object { .. }
            | Layout::Function { .. }
            | Layout::NullableObject
            | Layout::OptionObject => false,
        }
    }
}

fn bit_class(bit: TypeBit) -> Class {
    match bit {
        TypeBit::Number => Class::Number,
        TypeBit::Object | TypeBit::Closing | TypeBit::Nullable => Class::Object,
        TypeBit::From { types, bit } => Class::Unknown { types, bit },
    }
}

impl Context<'_> {
    /// How the values of a type lie in memory.
    pub(crate) fn layout_of(&self, ty: &Ty, scope: &TypeScope) -> Lowered<Layout> {
        self.layout_of_inside(ty, scope, &mut Vec::new())
    }

    /// Whether a flat two-word type was turned off after a place that cannot hold it.
    pub(crate) fn flat_is_disabled(&self, key: &FlatKey) -> bool {
        self.disabled_flats.contains(key)
    }

    /// The flat layout of a type of two words, if it is one.
    pub(crate) fn flat_layout(&self, ty: &Ty, scope: &TypeScope) -> Lowered<Option<Flat>> {
        Ok(match self.layout_of(ty, scope)? {
            Layout::Flat(flat) if flat.words == 2 => Some(flat),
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

    /// Where a field starts in words, how many words it takes, and its type.
    pub(crate) fn field_words(
        &self,
        ty: &Ty,
        variant: Option<&str>,
        name: &str,
        scope: &TypeScope,
    ) -> Lowered<(u32, u32, Ty)> {
        let layout = self.fields_of(ty, variant)?;
        let (position, ty) = layout.field(name)?;
        let position = usize::try_from(position).unwrap_or(usize::MAX);
        let mut offset = 0u32;
        for field in layout.fields.iter().take(position) {
            let part = self.declared(&field.ty, layout.parameters, &layout.arguments)?;
            offset = offset.saturating_add(u32::from(self.layout_of(&part, scope)?.words()));
        }
        let words = u32::from(self.layout_of(&ty, scope)?.words());
        Ok((offset, words, ty))
    }

    /// Where element `position` of a tuple starts in words.
    pub(crate) fn tuple_offset(
        &self,
        parts: &[Ty],
        position: usize,
        scope: &TypeScope,
    ) -> Lowered<(u32, u32, Ty)> {
        let ty = parts
            .get(position)
            .cloned()
            .ok_or(Problem::Broken("a tuple has no such element"))?;
        let mut offset = 0u32;
        for part in parts.iter().take(position) {
            offset = offset.saturating_add(u32::from(self.layout_of(part, scope)?.words()));
        }
        let words = u32::from(self.layout_of(&ty, scope)?.words());
        Ok((offset, words, ty))
    }

    /// The layout of a type, with the types around it that lead to it.
    pub(crate) fn layout_of_inside(
        &self,
        ty: &Ty,
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Layout> {
        if around.contains(ty) {
            return self.single_layout(ty, scope, around);
        }
        if self.naming.is_none()
            && let Ty::Named { id, arguments, .. } = ty
        {
            self.disable_generic_tuples(*id, arguments)?;
        }
        if let Some(option) = self.immediate_option(ty, scope, around)? {
            return Ok(if option.dynamic.is_some() {
                Layout::DynamicOption
            } else {
                Layout::NullableObject
            });
        }
        if self.naming.is_none()
            && !matches!(ty, Ty::Named { id, .. } if self.boxed_records.contains(id))
        {
            if let Some(layout) = self.single_field_inside(ty, scope, around)? {
                return Ok(layout);
            }
            if let Some(layout) = self.flat_value(ty, scope)?
                && let Layout::Flat(flat) = &layout
                && flat
                    .key
                    .as_ref()
                    .is_some_and(|key| !self.flat_is_disabled(key))
            {
                return Ok(layout);
            }
        }
        self.single_layout(ty, scope, around)
    }

    /// The layout of a record with one field, when that field takes one word: the record is that
    /// field's word itself, with no object around it.
    fn single_field_inside(
        &self,
        ty: &Ty,
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<Layout>> {
        if around.contains(ty) {
            return Ok(None);
        }
        let Ty::Named { id, arguments, .. } = ty else {
            return Ok(None);
        };
        if self.flat_is_disabled(&FlatKey::Named(*id)) {
            return Ok(None);
        }
        let declaration = self.declaration(*id)?;
        let Definition::Record(fields) = &declaration.definition else {
            return Ok(None);
        };
        let [field] = fields.as_ref() else {
            return Ok(None);
        };
        let field_ty = self.declared(&field.ty, &declaration.type_parameters, arguments)?;
        around.push(ty.clone());
        let layout = self.layout_of_inside(&field_ty, scope, around)?;
        around.pop();
        Ok((layout.words() == 1
            && !matches!(
                layout,
                Layout::Flat(_)
                    | Layout::NullableObject
                    | Layout::OptionObject
                    | Layout::DynamicOption
            ))
        .then_some(layout))
    }

    /// Whether a value of a type is flat now.
    pub(crate) fn is_flat(&self, ty: &Ty, scope: &TypeScope) -> Lowered<bool> {
        if self.naming.is_some()
            || matches!(ty, Ty::Named { id, .. } if self.boxed_records.contains(id))
        {
            return Ok(false);
        }
        if self
            .single_field_inside(ty, scope, &mut Vec::new())?
            .is_some()
        {
            return Ok(true);
        }
        Ok(matches!(self.layout_of(ty, scope)?, Layout::Flat(_)))
    }

    /// The layout of a value that is not flat.
    fn single_layout(&self, ty: &Ty, scope: &TypeScope, around: &mut Vec<Ty>) -> Lowered<Layout> {
        Ok(match ty {
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::Unit
            | Ty::Never
            | Ty::Row(_)
            | Ty::Effect { .. } => {
                let shape = NumberShape::of(ty).unwrap_or(NumberShape::Unit);
                Layout::Scalar(shape)
            }
            Ty::String | Ty::Tuple(_) => Layout::Object {
                closes: self.closes(ty),
            },
            Ty::Array(element) => Layout::Array {
                element: Box::new(self.layout_of_inside(element, scope, around)?),
                closes: self.closes(ty),
            },
            Ty::Function { .. } => Layout::Function {
                closes: self.closes(ty),
            },
            Ty::Named { id, arguments, .. } => {
                let declaration = self.declaration(*id)?;
                match &declaration.definition {
                    Definition::Wrapper(inner) => {
                        let inner =
                            self.declared(inner, &declaration.type_parameters, arguments)?;
                        around.push(ty.clone());
                        let layout = self.layout_of_inside(&inner, scope, around)?;
                        around.pop();
                        layout
                    }
                    Definition::Record(_) | Definition::Sum(_) => {
                        if self.core.known.option == Some(*id) {
                            Layout::OptionObject
                        } else {
                            Layout::Object {
                                closes: self.closes(ty),
                            }
                        }
                    }
                }
            }
            Ty::Parameter(_) | Ty::Associated(_) => position_layout(ty, scope)?,
        })
    }
}

/// The layout of a type parameter or a chosen type.
pub(crate) fn position_layout(ty: &Ty, scope: &TypeScope) -> Lowered<Layout> {
    let position = match ty {
        Ty::Parameter(name) => scope
            .names
            .parameters
            .iter()
            .position(|other| other == name),
        Ty::Associated(chosen) => scope
            .names
            .chosen
            .iter()
            .position(|other| types::same_type(other, chosen))
            .map(|position| scope.names.parameters.len() + position),
        Ty::Integer(_)
        | Ty::Float(_)
        | Ty::Char
        | Ty::Bool
        | Ty::String
        | Ty::Unit
        | Ty::Never
        | Ty::Named { .. }
        | Ty::Array(_)
        | Ty::Tuple(_)
        | Ty::Function { .. }
        | Ty::Row(_)
        | Ty::Effect { .. } => {
            return Err(Problem::Broken("a type that is not a type parameter"));
        }
    };
    let Some(position) = position else {
        return if matches!(ty, Ty::Associated(_)) {
            Err(Problem::NotYet(Feature::AssociatedType))
        } else {
            Err(Problem::Broken("an unknown type parameter"))
        };
    };
    if let Some(fixed) = scope.fixed.get(position) {
        return Ok(fixed.clone());
    }
    if scope.bits.is_none() {
        return Err(Problem::Broken("bits are missing"));
    }
    Ok(Layout::Dynamic(scope.bit(position)?))
}
