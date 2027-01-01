//! How the values of a type lie in memory: as one number, as an object, or flat in words.

use asterion_core::{Definition, FieldType, Ty};
use asterion_mir::{Class, TypeBit};

use crate::context::Context;
use crate::problem::{Feature, Lowered, Problem};
use crate::statics;
use crate::types::{self, TypeScope};

/// The largest number of words that a flat value takes.
pub(crate) const MOST_WORDS: u8 = 4;

use super::number_shape::NumberShape;

/// One field of a flat record or tuple.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FlatField {
    /// Where the first word of the field is, counted from zero.
    pub(crate) offset: u8,
    /// What the field is.
    pub(crate) layout: Layout,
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
}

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
            | Layout::Dynamic(_) => 1,
        }
    }

    /// The kind of number in each word, if the value is scalar or flat.
    pub(crate) fn leaves(&self) -> Vec<NumberShape> {
        match self {
            Layout::Scalar(shape) => vec![*shape],
            Layout::Flat(flat) => flat.leaves.to_vec(),
            Layout::Object { .. }
            | Layout::Array { .. }
            | Layout::Function { .. }
            | Layout::Dynamic(_) => Vec::new(),
        }
    }

    /// Whether the value is a number or flat, not an object.
    pub(crate) fn is_number(&self) -> bool {
        matches!(self, Layout::Scalar(_) | Layout::Flat(_))
    }

    /// The class of a local that holds a value of this layout.
    pub(crate) fn class(&self) -> Class {
        match self {
            Layout::Scalar(_) | Layout::Flat(_) => Class::Number,
            Layout::Dynamic(bit) => bit_class(*bit),
            Layout::Object { .. } | Layout::Array { .. } | Layout::Function { .. } => Class::Object,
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
        }
    }

    /// Whether the layout has a class that is known only at run time.
    pub(crate) fn is_dynamic(&self) -> bool {
        match self {
            Layout::Dynamic(_) => true,
            Layout::Array { element, .. } => element.is_dynamic(),
            Layout::Scalar(_)
            | Layout::Flat(_)
            | Layout::Object { .. }
            | Layout::Function { .. } => false,
        }
    }
}

fn bit_class(bit: TypeBit) -> Class {
    match bit {
        TypeBit::Number => Class::Number,
        TypeBit::Object | TypeBit::Closing => Class::Object,
        TypeBit::From { types, bit } => Class::Unknown { types, bit },
    }
}

impl Context<'_> {
    /// How the values of a type lie in memory.
    pub(crate) fn layout_of(&self, ty: &Ty, scope: &TypeScope) -> Lowered<Layout> {
        self.layout_of_inside(ty, scope, &mut Vec::new())
    }

    /// The layout of a type, with the types around it that lead to it.
    fn layout_of_inside(
        &self,
        ty: &Ty,
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Layout> {
        if around.contains(ty) {
            return self.single_layout(ty, scope, around);
        }
        if self.naming.is_none() {
            if let Some(layout) = self.single_field_inside(ty, scope, around)? {
                return Ok(layout);
            }
            if let Some(layout) = self.flat_value(ty, scope, &mut Vec::new())?
                && let Layout::Flat(flat) = &layout
                && flat.words == 1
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
        Ok((layout.words() == 1 && !matches!(layout, Layout::Flat(_))).then_some(layout))
    }

    /// Whether a value of a type is flat now.
    pub(crate) fn is_flat(&self, ty: &Ty, scope: &TypeScope) -> Lowered<bool> {
        if self.naming.is_some() {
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
                    Definition::Record(_) | Definition::Sum(_) => Layout::Object {
                        closes: self.closes(ty),
                    },
                }
            }
            Ty::Parameter(_) | Ty::Associated(_) => position_layout(ty, scope)?,
        })
    }
}

/// The layout of a type parameter or a chosen type.
fn position_layout(ty: &Ty, scope: &TypeScope) -> Lowered<Layout> {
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

impl Context<'_> {
    /// The flat layout of a value when it is only made of numbers, or `None` if it has an object or is too large.
    fn flat_value(
        &self,
        ty: &Ty,
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<Layout>> {
        if let Some(shape) = NumberShape::of(ty) {
            return Ok(Some(Layout::Scalar(shape)));
        }
        if around.contains(ty) {
            return Ok(None);
        }
        match ty {
            Ty::Named { id, arguments, .. } => {
                let declaration = self.declaration(*id)?;
                match &declaration.definition {
                    Definition::Wrapper(inner) => {
                        let inner =
                            self.declared(inner, &declaration.type_parameters, arguments)?;
                        self.flat_value(&inner, scope, around)
                    }
                    Definition::Record(fields) => {
                        if !declaration.type_parameters.is_empty() {
                            return Ok(None);
                        }
                        let fields = Fields {
                            list: fields,
                            names: &declaration.type_parameters,
                            arguments,
                        };
                        around.push(ty.clone());
                        let result = self.flat_fields(fields, scope, around)?;
                        around.pop();
                        Ok(result)
                    }
                    Definition::Sum(_) => Ok(None),
                }
            }
            Ty::Tuple(parts) => self.flat_tuple(parts, scope, around),
            Ty::Parameter(_) | Ty::Associated(_) => {
                let layout = position_layout(ty, scope)?;
                Ok((layout.is_number() && !layout.is_dynamic()).then_some(layout))
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::Unit
            | Ty::Never
            | Ty::String
            | Ty::Array(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(None),
        }
    }

    /// The flat layout of a tuple that is only made of numbers.
    fn flat_tuple(
        &self,
        parts: &[Ty],
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<Layout>> {
        if parts.is_empty() || parts.iter().any(statics::has_parameter) {
            return Ok(None);
        }
        let fields: Vec<FieldType> = parts
            .iter()
            .enumerate()
            .map(|(position, ty)| FieldType {
                name: format!("_{position}"),
                ty: ty.clone(),
            })
            .collect();
        self.flat_parts(&fields, scope, around)
    }

    /// The flat layout of a record's fields.
    fn flat_fields(
        &self,
        fields: Fields<'_>,
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<Layout>> {
        if fields.list.is_empty() {
            return Ok(None);
        }
        let mut resolved = Vec::new();
        for field in fields.list {
            let ty = self.declared(&field.ty, fields.names, fields.arguments)?;
            resolved.push(FieldType {
                name: field.name.clone(),
                ty,
            });
        }
        self.flat_parts(&resolved, scope, around)
    }

    /// The flat layout of fields that are all numbers.
    fn flat_parts(
        &self,
        fields: &[FieldType],
        scope: &TypeScope,
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<Layout>> {
        let mut placed = Vec::new();
        let mut leaves = Vec::new();
        for field in fields {
            let Some(layout) = self.flat_value(&field.ty, scope, around)? else {
                return Ok(None);
            };
            let words = layout.words();
            let offset = u8::try_from(leaves.len()).unwrap_or(u8::MAX);
            let end = u32::from(offset).saturating_add(u32::from(words));
            if end > u32::from(MOST_WORDS) {
                return Ok(None);
            }
            leaves.extend(layout.leaves());
            placed.push(FlatField { offset, layout });
        }
        let words = u8::try_from(leaves.len()).unwrap_or(u8::MAX);
        if words == 0 || words > MOST_WORDS {
            return Ok(None);
        }
        Ok(Some(Layout::Flat(Flat {
            words,
            leaves: leaves.into(),
            fields: placed.into(),
        })))
    }
}

/// A record's fields and the types that its declaration's parameters stand for.
#[derive(Clone, Copy)]
struct Fields<'fields> {
    list: &'fields [FieldType],
    names: &'fields [String],
    arguments: &'fields [Ty],
}
