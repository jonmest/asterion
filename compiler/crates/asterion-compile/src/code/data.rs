//! Records, variants, tuples, and lists.

use asterion_check::Creator;
use asterion_core::{Expr, Field};
use asterion_diag::ErrorReported;
use asterion_resolve::{ExprId, FieldValue, TypeDefinition};
use asterion_span::NodeId;

use crate::code::lowering::Lowering;

/// The name of a field that has none in the code.
pub(crate) fn field_name(position: usize) -> String {
    format!("_{position}")
}

impl Lowering<'_, '_> {
    /// `Order { id: 1 }`
    pub(crate) fn record(
        &mut self,
        id: ExprId,
        values: &[FieldValue],
    ) -> Result<Expr, ErrorReported> {
        let creator = self.creator(id)?;
        Ok(Expr::Create {
            ty: self.ty_of(id)?,
            variant: creator.variant.map(|name| self.code.project.text(name)),
            fields: self.fields(values)?.into(),
        })
    }

    fn fields(&mut self, values: &[FieldValue]) -> Result<Vec<Field>, ErrorReported> {
        let mut fields = Vec::new();
        for value in values {
            fields.push(Field {
                name: self.code.project.text(value.name),
                value: self.expr(value.value)?,
            });
        }
        Ok(fields)
    }

    /// `{ order with total: 5 }` becomes a new record, which copies the other fields.
    pub(crate) fn update(
        &mut self,
        id: ExprId,
        base: ExprId,
        values: &[FieldValue],
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let base_ty = self.ty_of(base)?;
        let definition = if let asterion_core::Ty::Named { id, .. } = base_ty {
            self.code.definition(id)
        } else {
            None
        };
        let Some(TypeDefinition::Record(declared)) = definition else {
            return Err(self.broken(node, "only records can be copied"));
        };
        let base = self.expr(base)?;
        let mut steps = Vec::new();
        let record = if let Expr::Variable(variable) = self.expressions[base] {
            variable
        } else {
            let variable = self.variable("record".to_owned(), base_ty.clone());
            steps.push(self.keep(variable, base));
            variable
        };
        let mut fields = self.fields(values)?;
        let is_given =
            |field: &asterion_resolve::Field| values.iter().any(|value| value.name == field.name);
        let others = declared.iter().filter(|field| !is_given(field));
        for field in others {
            let name = self.code.project.text(field.name);
            let value = self.expressions.alloc(Expr::Variable(record));
            let value = self.expressions.alloc(Expr::Field {
                value,
                name: name.clone(),
            });
            fields.push(Field { name, value });
        }
        let created = Expr::Create {
            ty: base_ty,
            variant: None,
            fields: fields.into(),
        };
        Ok(self.after(steps, created))
    }

    /// `Some`, `None`, or `Email` without arguments after it.
    pub(crate) fn constructor(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let creator = self.creator(id)?;
        let node = self.node(id);
        let asterion_core::Ty::Function {
            parameters, result, ..
        } = self.ty_of(id)?
        else {
            let ty = self.ty_of(id)?;
            return self.create(creator, ty, Vec::new(), node);
        };
        let mut variables = Vec::new();
        let mut values = Vec::new();
        for ty in parameters {
            let variable = self.variable("value".to_owned(), ty);
            variables.push(variable);
            values.push(self.expressions.alloc(Expr::Variable(variable)));
        }
        let created = self.create(creator, *result, values, node)?;
        Ok(Expr::Closure {
            parameters: variables.into(),
            effects: asterion_core::Ty::pure(),
            value: self.expressions.alloc(created),
        })
    }

    /// Creates a value whose fields have no names.
    pub(crate) fn create(
        &mut self,
        creator: Creator,
        ty: asterion_core::Ty,
        values: Vec<asterion_core::ExprId>,
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        if let Some(name) = creator.variant {
            let fields = values.into_iter().enumerate();
            let fields = fields.map(|(position, value)| Field {
                name: field_name(position),
                value,
            });
            return Ok(Expr::Create {
                ty,
                variant: Some(self.code.project.text(name)),
                fields: fields.collect(),
            });
        }
        match values[..] {
            [value] => Ok(Expr::Wrap { ty, value }),
            _ => Err(self.broken(node, "an `opaque` type wraps one value")),
        }
    }

    pub(crate) fn creator(&mut self, id: ExprId) -> Result<Creator, ErrorReported> {
        let creator = self.code.checked.created.get(&id).copied();
        let node = self.node(id);
        creator.ok_or_else(|| self.broken(node, "it is not known what this creates"))
    }

    /// `[a, b]` or `[a, ..rest]`
    pub(crate) fn list(
        &mut self,
        id: ExprId,
        elements: &[ExprId],
        rest: Option<ExprId>,
    ) -> Result<Expr, ErrorReported> {
        let elements = elements.iter().map(|element| self.expr(*element));
        Ok(Expr::List {
            elements: elements.collect::<Result<_, _>>()?,
            rest: rest.map(|rest| self.expr(rest)).transpose()?,
            ty: self.ty_of(id)?,
        })
    }

    /// `a.0`
    pub(crate) fn element(&mut self, value: ExprId, position: u32) -> Result<Expr, ErrorReported> {
        let node = self.node(value);
        let position = usize::try_from(position);
        Ok(Expr::Element {
            value: self.expr(value)?,
            position: position.map_err(|_| self.broken(node, "this tuple is too long"))?,
        })
    }
}
