//! Records, variants, and tuples in an array whose parts are all written in the program, such as the
//! rows of a table: they are static objects, as texts are. So a long table is data in the program,
//! and no code that makes each row when it is needed. Elsewhere such a value is made as all others
//! are, because the code around it often needs only its fields, as a loop does those of `0..10`.

use asterion_abi::Kind;
use asterion_core::{Expr, ExprId, Field, Float, Literal, Ty, VariableId};
use asterion_mir::{Static, StaticField, StaticId, Value};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};

impl Lowering<'_, '_> {
    /// The static object for an element that creates an object from what is written in the program, or
    /// `None` for all others.
    pub(crate) fn constant_object(&mut self, id: ExprId) -> Lowered<Option<Valued>> {
        if !self.is_constant(id) {
            return Ok(None);
        }
        let (StaticField::Static(object), ty) = self.constant(id)? else {
            return Ok(None);
        };
        self.assign("constant", ty, Value::Static(object)).map(Some)
    }

    /// Whether everything in an expression is written in the program.
    fn is_constant(&self, id: ExprId) -> bool {
        if let Some(ty) = self.constant_type(id)
            && self.is_flat_type(&ty)
        {
            return false;
        }
        let expression = &self.body.expressions[id];
        if let Expr::Create { fields, .. } = expression {
            fields.iter().all(|field| self.is_constant(field.value))
        } else if let Expr::Tuple(parts) = expression {
            parts.iter().all(|part| self.is_constant(*part))
        } else if let Expr::Wrap { value, .. } = expression {
            self.is_constant(*value)
        } else if let Expr::Array { elements, .. } = expression {
            elements.iter().all(|element| self.is_constant(*element))
        } else if let Expr::Closure {
            parameters, value, ..
        } = expression
        {
            self.is_alone(parameters, *value)
        } else {
            matches!(expression, Expr::Literal(_))
        }
    }

    /// The type of a constant expression, if it has one that constant code knows.
    fn constant_type(&self, id: ExprId) -> Option<Ty> {
        let expression = &self.body.expressions[id];
        match expression {
            Expr::Literal(literal) => Some(match literal {
                Literal::Unit => Ty::Unit,
                Literal::String(_) => Ty::String,
                Literal::Integer(_, integer) => Ty::Integer(*integer),
                Literal::Float(_, float) => Ty::Float(*float),
                Literal::Char(_) => Ty::Char,
                Literal::Bool(_) => Ty::Bool,
            }),
            Expr::Create { ty, .. } | Expr::Wrap { ty, .. } => Some(ty.clone()),
            Expr::Tuple(parts) => {
                let parts: Option<Vec<Ty>> =
                    parts.iter().map(|part| self.constant_type(*part)).collect();
                parts.map(|parts| Ty::Tuple(parts.into()))
            }
            Expr::Variable(_)
            | Expr::Closure { .. }
            | Expr::Block { .. }
            | Expr::Match { .. }
            | Expr::Loop { .. }
            | Expr::Assign { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Return(_)
            | Expr::Panic(_)
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer { .. }
            | Expr::Try { .. }
            | Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Value(_)
            | Expr::BuiltIn { .. }
            | Expr::Perform { .. }
            | Expr::Array { .. }
            | Expr::List { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Text { .. }
            | Expr::Join(_) => None,
        }
    }

    /// Whether a type is represented flat now, or as an optional object.
    fn is_flat_type(&self, ty: &Ty) -> bool {
        self.context.is_flat(ty, &self.scope).is_ok_and(|flat| flat)
            || self.context.layout_of(ty, &self.scope).is_ok_and(|layout| {
                matches!(
                    layout,
                    crate::type_words::layout::Layout::NullableObject
                        | crate::type_words::layout::Layout::OptionObject
                        | crate::type_words::layout::Layout::DynamicOption
                )
            })
    }

    /// Whether the code of a closure uses nothing from outside.
    fn is_alone(&self, parameters: &[VariableId], value: ExprId) -> bool {
        self.scope.captured().is_empty()
            && self.evidence.is_empty()
            && (self.free_variables(parameters, value)).is_ok_and(|free| free.is_empty())
    }

    /// The static object for a record with functions, if everything in it is written in the program,
    /// such as the field `.title` (EXP-67), or `None` for all others.
    pub(crate) fn constant_functions(&mut self, id: ExprId) -> Lowered<Option<Valued>> {
        let Expr::Create { fields, .. } = &self.body.expressions[id] else {
            return Ok(None);
        };
        let is_function =
            |field: &Field| matches!(self.body.expressions[field.value], Expr::Closure { .. });
        if !fields.iter().any(is_function) {
            return Ok(None);
        }
        self.constant_object(id)
    }

    fn constant(&mut self, id: ExprId) -> Lowered<(StaticField, Ty)> {
        let body = self.body;
        let expression = &body.expressions[id];
        if let Expr::Create {
            ty,
            variant,
            fields,
        } = expression
        {
            let object = self.constant_fields(ty, variant.as_deref(), fields)?;
            Ok((StaticField::Static(object), ty.clone()))
        } else if let Expr::Tuple(parts) = expression {
            let parts = parts.iter().map(|part| self.constant(*part));
            let parts: Vec<_> = parts.collect::<Lowered<_>>()?;
            let (fields, types): (_, Vec<_>) = parts.into_iter().unzip();
            let object = self.constant_with(0, fields)?;
            Ok((StaticField::Static(object), Ty::Tuple(types.into())))
        } else if let Expr::Array { ty, elements } = expression {
            let object = self.constant_array_id(elements)?;
            Ok((StaticField::Static(object), ty.clone()))
        } else if let Expr::Wrap { ty, value } = expression {
            Ok((self.constant(*value)?.0, ty.clone()))
        } else if let Expr::Closure {
            parameters,
            effects,
            value,
        } = expression
        {
            let made = self.closure_code(parameters, effects, *value)?;
            let object = self.context.static_closure(made.code)?;
            Ok((StaticField::Static(object), made.ty))
        } else if let Expr::Literal(Literal::String(text)) = expression {
            let text = self.context.text(text)?;
            Ok((StaticField::Static(text), Ty::String))
        } else if let Expr::Literal(literal) = expression {
            let (ty, bits) = literal_bits(literal)?;
            Ok((StaticField::Number(bits), ty))
        } else {
            Err(Problem::Broken("a constant that has to be computed"))
        }
    }

    /// A record or variant with these fields, which are stored in the order of the declaration.
    fn constant_fields(
        &mut self,
        ty: &Ty,
        variant: Option<&str>,
        fields: &[Field],
    ) -> Lowered<StaticId> {
        let layout = self.context.fields_of(ty, variant)?;
        if layout.fields.is_empty() {
            return self.context.empty_variant(layout.tag);
        }
        let mut constants = Vec::new();
        for declared in layout.fields {
            let found = fields.iter().find(|field| field.name == declared.name);
            let found = found.ok_or(Problem::Broken("a field has no value"))?;
            constants.push(self.constant(found.value)?.0);
        }
        self.constant_with(layout.tag, constants)
    }

    fn constant_with(&mut self, tag: u16, fields: Vec<StaticField>) -> Lowered<StaticId> {
        self.context.add_static(Static::Object {
            kind: Kind::Fields,
            tag,
            fields,
        })
    }

    /// The static array for an array whose elements are all written in the program, or `None` for
    /// all others.
    pub(crate) fn constant_array(
        &mut self,
        ty: &Ty,
        elements: &[ExprId],
    ) -> Lowered<Option<Valued>> {
        if !elements.iter().all(|element| self.is_constant(*element)) {
            return Ok(None);
        }
        let object = self.constant_array_id(elements)?;
        self.assign("constant", ty.clone(), Value::Static(object))
            .map(Some)
    }

    /// The static array of these constant elements.
    fn constant_array_id(&mut self, elements: &[ExprId]) -> Lowered<StaticId> {
        let mut fields = Vec::with_capacity(elements.len());
        for element in elements {
            fields.push(self.constant(*element)?.0);
        }
        let kind = if fields
            .iter()
            .any(|field| matches!(field, StaticField::Static(_)))
        {
            Kind::Objects
        } else {
            Kind::Numbers
        };
        self.context.add_static(Static::Array {
            kind,
            elements: fields,
        })
    }
}

/// The type of a literal that is no text, and the word that stands for it.
pub(crate) fn literal_bits(literal: &Literal) -> Lowered<(Ty, u64)> {
    Ok(match literal {
        Literal::Integer(value, integer) => (Ty::Integer(*integer), integer_bits(*value)?),
        Literal::Float(text, float) => (Ty::Float(*float), float_bits(text, *float)?),
        Literal::Char(character) => (Ty::Char, u64::from(u32::from(*character))),
        Literal::Bool(value) => (Ty::Bool, u64::from(*value)),
        Literal::Unit => (Ty::Unit, 0),
        Literal::String(_) => return Err(Problem::Broken("a text is no number")),
    })
}

/// The bits of a whole number, in two's complement.
fn integer_bits(value: i128) -> Lowered<u64> {
    if let Ok(value) = i64::try_from(value) {
        return Ok(value.cast_unsigned());
    }
    u64::try_from(value).map_err(|_| Problem::Broken("a whole number that needs more than 64 bits"))
}

/// The bits of a floating-point number. An `f32` has its bits in the lower half.
fn float_bits(text: &str, float: Float) -> Lowered<u64> {
    let text: String = text.chars().filter(|character| *character != '_').collect();
    let broken = |_| Problem::Broken("a floating-point number that cannot be read");
    match float {
        Float::F32 => Ok(u64::from(text.parse::<f32>().map_err(broken)?.to_bits())),
        Float::F64 => Ok(text.parse::<f64>().map_err(broken)?.to_bits()),
    }
}
