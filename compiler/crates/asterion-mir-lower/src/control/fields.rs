//! Testing the fields and elements of records, tuples, and variants in patterns.

use asterion_abi::RuntimeFunction;
use asterion_core::{FieldPattern, Pattern, PatternId, Ty};

use crate::code::arrays;
use crate::code::flat::values;
use crate::code::function::{Lowering, ValueWords, Valued};
use crate::context::Layout;
use crate::problem::{Feature, Lowered, Problem};
use asterion_mir::{LabelId, Value};

impl Lowering<'_, '_> {
    /// Tests the fields of a record, a tuple-like record, or a variant.
    pub(crate) fn test_fields_pattern(
        &mut self,
        value: &Valued,
        variant: Option<&str>,
        fields: &[FieldPattern],
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let body = self.body;
        let layout = self.context.fields_of(&value.ty, variant)?;
        if let Some(option) = self.immediate_option(&value.ty)? {
            if variant.is_none() {
                return Err(Problem::Broken("an option pattern without a name"));
            }
            let (is_some, payload) = if option.dynamic.is_some() {
                let (is_some, payload) = self.option_parts(value, &option)?;
                (is_some, Some(payload))
            } else {
                let local = value.local()?;
                (local, None)
            };
            if let Some(fail) = fail {
                let zero = self.number(Ty::Integer(asterion_core::Integer::U16), 0)?;
                let operator = if layout.tag == option.none_tag {
                    asterion_mir::Comparison::Equal
                } else if layout.tag == option.some_tag {
                    asterion_mir::Comparison::NotEqual
                } else {
                    return Err(Problem::Broken("an option variant that does not exist"));
                };
                let comparison = Value::Compare {
                    operator,
                    compared: asterion_mir::Compared::Word,
                    left: is_some,
                    right: zero.local()?,
                };
                let fits = self.assign("fits", Ty::Bool, comparison)?;
                self.leave_unless(fits.local()?, fail);
            }
            if layout.tag == option.some_tag {
                for field in fields {
                    if matches!(body.patterns[field.pattern], Pattern::Any) {
                        continue;
                    }
                    let (_, _, ty) =
                        self.context
                            .field_words(&value.ty, variant, &field.name, &self.scope)?;
                    let words = match payload {
                        Some(payload) => ValueWords::one(payload),
                        None => value.words.clone(),
                    };
                    let part = Valued { words, ty };
                    self.test_pattern(field.pattern, &part, fail)?;
                }
            }
            return Ok(());
        }
        if self.flat_words(&value.ty)?.is_some() {
            for field in fields {
                if matches!(body.patterns[field.pattern], Pattern::Any) {
                    continue;
                }
                let (offset, _, ty) =
                    self.context
                        .field_words(&value.ty, variant, &field.name, &self.scope)?;
                let part = values::flat_component(value, offset, ty)?;
                self.test_pattern(field.pattern, &part, fail)?;
            }
            return Ok(());
        }
        if self.context.is_flat(&value.ty, &self.scope)? {
            return self.test_flat_fields(value, &layout, fields, fail);
        }
        if let (Some(fail), Some(_)) = (fail, variant) {
            let tag_value = value.local()?;
            let tag = self.assign(
                "tag",
                Ty::Integer(asterion_core::Integer::U16),
                Value::Tag(tag_value),
            )?;
            let tag_local = tag.local()?;
            self.test_word(tag_local, u64::from(layout.tag), fail)?;
        }
        self.test_object_fields(value, variant, fields, fail)
    }

    /// Tests the fields of a variant whose tag is already known to be the one that fits.
    pub(crate) fn test_fields_after_tag(
        &mut self,
        value: &Valued,
        variant: Option<&str>,
        fields: &[FieldPattern],
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        self.test_object_fields(value, variant, fields, fail)
    }

    /// Tests and binds the fields of an object.
    fn test_object_fields(
        &mut self,
        value: &Valued,
        variant: Option<&str>,
        fields: &[FieldPattern],
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let body = self.body;
        let object = self.object_local(value)?;
        for field in fields {
            if matches!(body.patterns[field.pattern], Pattern::Any) {
                continue;
            }
            let (offset, _, ty) =
                self.context
                    .field_words(&value.ty, variant, &field.name, &self.scope)?;
            let part = self.object_component(object, offset, ty, &field.name)?;
            self.test_pattern(field.pattern, &part, fail)?;
        }
        Ok(())
    }

    /// Tests the fields of a flat record, whose word is the field's value.
    fn test_flat_fields(
        &mut self,
        value: &Valued,
        layout: &Layout<'_>,
        fields: &[FieldPattern],
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let body = self.body;
        for field in fields {
            if matches!(body.patterns[field.pattern], Pattern::Any) {
                continue;
            }
            let (_, ty) = layout.field(&field.name)?;
            let part = Valued {
                words: value.words.clone(),
                ty,
            };
            self.test_pattern(field.pattern, &part, fail)?;
        }
        Ok(())
    }

    /// Gives the array of the elements from a position on to the variable of `..rest`.
    pub(crate) fn rest_of_array(
        &mut self,
        rest: Option<PatternId>,
        from: usize,
        value: &Valued,
    ) -> Lowered<()> {
        let Some(rest) = rest else {
            return Ok(());
        };
        // `..` alone wants nothing.
        let Pattern::Variable(variable, _) = &self.body.patterns[rest] else {
            return Ok(());
        };
        // An opaque type around the array looks as the array does.
        let ty = self.body.variables[*variable].ty.clone();
        let from = u64::try_from(from).map_err(|_| Problem::Broken("a large pattern"))?;
        let count = Ty::Integer(asterion_core::Integer::Usize);
        let from = self.number(count.clone(), from)?;
        let array_local = value.local()?;
        let length = self.assign("length", count.clone(), Value::Length(array_local))?;
        let to_local = length.local()?;
        let element = arrays::element_type(&value.ty)?;
        let value = if self.flat_words(&element)?.is_some() {
            Value::Runtime(
                RuntimeFunction::ArraySliceOwnedWide,
                vec![array_local, from.local()?, to_local],
            )
        } else {
            let objects = self.holds_objects(&element)?;
            Value::Runtime(
                RuntimeFunction::ArraySliceOwned,
                vec![array_local, from.local()?, to_local, objects],
            )
        };
        let rest_value = self.assign("rest", ty, value)?;
        self.bind_pattern(rest, &rest_value)
    }

    pub(crate) fn test_tuple(
        &mut self,
        parts: &[PatternId],
        value: &Valued,
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        if value.ty == Ty::Never {
            // The code that gives the value never gets here, so its parts are never read.
            for part in parts {
                self.test_pattern(*part, value, fail)?;
            }
            return Ok(());
        }
        let types = match &value.ty {
            Ty::Tuple(types) => types.to_vec(),
            // A type that a bound fixes to a tuple: the pattern shows the types of the parts.
            Ty::Associated(_) => self.shown_types(parts)?,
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
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => {
                return Err(Problem::Broken(
                    "a tuple pattern for a value that is not a tuple",
                ));
            }
        };
        let flat = self.flat_words(&value.ty)?.is_some();
        let object = if flat {
            None
        } else {
            Some(self.object_local(value)?)
        };
        for (position, part) in parts.iter().enumerate() {
            let (offset, _, ty) = self.context.tuple_offset(&types, position, &self.scope)?;
            let element = match object {
                Some(object) => self.object_component(object, offset, ty, "element")?,
                None => values::flat_component(value, offset, ty)?,
            };
            self.test_pattern(*part, &element, fail)?;
        }
        Ok(())
    }

    /// The types of the parts of a tuple pattern, from the variables in it.
    fn shown_types(&self, parts: &[PatternId]) -> Lowered<Vec<Ty>> {
        let body = self.body;
        let mut found = Vec::new();
        for part in parts {
            found.push(match &body.patterns[*part] {
                Pattern::Any => Ty::Unit,
                Pattern::Variable(variable, _) => body.variables[*variable].ty.clone(),
                Pattern::Tuple(inner) => Ty::Tuple(self.shown_types(inner)?.into()),
                Pattern::Literal(_)
                | Pattern::Array { .. }
                | Pattern::Fields { .. }
                | Pattern::Wrapped(_)
                | Pattern::Or(_) => {
                    return Err(Problem::NotYet(Feature::AssociatedType));
                }
            });
        }
        Ok(found)
    }
}
