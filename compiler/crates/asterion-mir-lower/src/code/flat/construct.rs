//! Lowering records, tuples, fields, and elements of tuples.

use asterion_core::{ExprId, Field, Ty};
use asterion_mir::Value;

use crate::code::flat::values;
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};

impl Lowering<'_, '_> {
    /// `(a, b)`
    pub(crate) fn tuple(&mut self, parts: &[ExprId]) -> Lowered<Valued> {
        let mut values = Vec::new();
        let mut types = Vec::new();
        for part in parts {
            let part = self.expression(*part)?;
            types.push(part.ty.clone());
            values.push(part);
        }
        let ty = Ty::Tuple(types.into());
        if let Some(key) = self.flat_words(&ty)? {
            let [first, second] = &values[..] else {
                return Err(Problem::Broken("a flat tuple with another length"));
            };
            let first = self.one(first)?;
            let second = self.one(second)?;
            return Ok(Valued::flat(first, second, key, ty));
        }
        let mut fields = Vec::new();
        for value in &values {
            fields.extend(value.locals());
        }
        let value = Value::New { tag: 0, fields };
        self.assign("tuple", ty, value)
    }

    /// `Point { x: 1, y: 2 }` or `Circle(1)`. The fields are computed in the order of the code,
    /// and stored in the order of the declaration.
    pub(crate) fn create(
        &mut self,
        ty: &Ty,
        variant: Option<&str>,
        fields: &[Field],
    ) -> Lowered<Valued> {
        let mut computed = Vec::new();
        for field in fields {
            computed.push((field.name.as_str(), self.expression(field.value)?));
        }
        let layout = self.context.fields_of(ty, variant)?;
        if let Some(option) = self.immediate_option(ty)? {
            if layout.tag == option.some_tag {
                let declared = layout
                    .fields
                    .first()
                    .ok_or(Problem::Broken("an option with no value"))?;
                let found = computed.iter().find(|(name, _)| *name == declared.name);
                let (_, value) = found.ok_or(Problem::Broken("a field has no value"))?;
                let field = self.one(value)?;
                if option.dynamic.is_none() {
                    return Ok(Valued::one(field, ty.clone()));
                }
                return self.option_dynamic_created(ty, &option, Some(field));
            }
            if layout.tag == option.none_tag && layout.fields.is_empty() {
                if option.dynamic.is_none() {
                    return self.assign("none", ty.clone(), Value::Absent);
                }
                return self.option_dynamic_created(ty, &option, None);
            }
            return Err(Problem::Broken("an option variant with fields"));
        }
        if layout.fields.is_empty() {
            let empty = self.context.empty_variant(layout.tag)?;
            return self.assign("variant", ty.clone(), Value::Static(empty));
        }
        if let Some(key) = self.flat_words(ty)? {
            let mut locals = Vec::new();
            for declared in layout.fields {
                let found = computed.iter().find(|(name, _)| *name == declared.name);
                let (_, value) = found.ok_or(Problem::Broken("a field has no value"))?;
                locals.push(self.one(value)?);
            }
            let [first, second] = locals.as_slice() else {
                return Err(Problem::Broken(
                    "a flat record with another number of fields",
                ));
            };
            return Ok(Valued::flat(*first, *second, key, ty.clone()));
        }
        if self.context.is_flat(ty, &self.scope)? {
            let declared = layout
                .fields
                .first()
                .ok_or(Problem::Broken("a flat record without a field"))?;
            let found = computed.iter().find(|(name, _)| *name == declared.name);
            let (_, value) = found.ok_or(Problem::Broken("a field has no value"))?;
            let mut value = value.clone();
            value.ty = ty.clone();
            return Ok(value);
        }
        let mut locals = Vec::new();
        for declared in layout.fields {
            let found = computed.iter().find(|(name, _)| *name == declared.name);
            let (_, value) = found.ok_or(Problem::Broken("a field has no value"))?;
            locals.extend(value.locals());
        }
        let value = Value::New {
            tag: layout.tag,
            fields: locals,
        };
        self.assign("created", ty.clone(), value)
    }

    /// `pair.0`
    pub(crate) fn element(&mut self, value: ExprId, position: usize) -> Lowered<Valued> {
        let value = self.expression(value)?;
        let Ty::Tuple(parts) = &value.ty else {
            return Err(Problem::Broken("an element of a value that is not a tuple"));
        };
        let parts = parts.to_vec();
        let (offset, _, ty) = self.context.tuple_offset(&parts, position, &self.scope)?;
        if let Some(key) = self.flat_words(&value.ty)? {
            let _ = key;
            return values::flat_component(&value, offset, ty);
        }
        let object = self.object_local(&value)?;
        self.object_component(object, offset, ty, "element")
    }

    /// `point.x`
    pub(crate) fn field(&mut self, value: ExprId, name: &str) -> Lowered<Valued> {
        let value = self.expression(value)?;
        let ty_value = value.ty.clone();
        let (offset, _, ty) = self
            .context
            .field_words(&ty_value, None, name, &self.scope)?;
        if let Some(_key) = self.flat_words(&ty_value)? {
            return values::flat_component(&value, offset, ty);
        }
        if self.context.is_flat(&ty_value, &self.scope)? {
            let mut value = value;
            value.ty = ty;
            return Ok(value);
        }
        let object = self.object_local(&value)?;
        self.object_component(object, offset, ty, name)
    }
}
