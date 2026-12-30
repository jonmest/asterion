//! Records, variants, tuples, lists, and arrays.

use asterion_check::Creator;
use asterion_core::{BuiltIn, Effects, Expr, Field, Step, VariableId};
use asterion_diag::ErrorReported;
use asterion_resolve::{ExprId, FieldValue, NamedField, TypeDefinition};
use asterion_span::NodeId;

use crate::code::lowering::Lowering;

/// The name of a field that has none in the code.
pub(crate) fn field_name(position: usize) -> String {
    format!("_{position}")
}

/// The position of an element, which is calculated only once.
struct Position {
    /// The element, such as `rows[i]`.
    element: ExprId,
    /// Contains the position.
    variable: VariableId,
}

/// What an assignment changes.
struct Old {
    /// Contains the value from before.
    variable: VariableId,
    /// The positions in a place such as `rows[i][j]`.
    positions: Vec<Position>,
}

impl Old {
    /// The variable with the position of an element.
    fn position(&self, place: ExprId) -> Option<VariableId> {
        let mut positions = self.positions.iter();
        let found = positions.find(|position| position.element == place);
        found.map(|position| position.variable)
    }
}

/// For a bug in the compiler.
const NO_POSITION: &str = "the position of an element was not kept";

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

    /// `.title`: the record that the called function makes of its arguments. So
    /// it can be a part of the program that is there from the start, as a text is.
    // [EXP-67]
    pub(crate) fn named_field(
        &mut self,
        id: ExprId,
        named: &NamedField,
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let Some(call) = named.value else {
            return Err(self.broken(node, "nothing says what a field by its name is"));
        };
        let ty = self.ty_of(call)?;
        let definition = if let asterion_core::Ty::Named { id, .. } = ty {
            self.code.definition(id)
        } else {
            None
        };
        let (
            Some(TypeDefinition::Record(declared)),
            asterion_resolve::Expr::Call { arguments, .. },
        ) = (definition, &self.code.body.expressions[call].content)
        else {
            return Err(self.broken(node, "a field by its name is no record"));
        };
        let mut fields = Vec::new();
        for (field, argument) in declared.iter().zip(arguments) {
            fields.push(Field {
                name: self.code.project.text(field.name),
                value: self.expr(argument.value)?,
            });
        }
        Ok(Expr::Create {
            ty,
            variant: None,
            fields: fields.into(),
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

    /// `{ ..order, total: 5 }` becomes a new record, which copies the other fields.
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
        let fields = self.fields(values)?;
        let mut steps = Vec::new();
        // The new values could change a variable, but the copy was made before that.
        let is_changed = fields.iter().any(|field| self.can_change(field.value));
        let record = if let Expr::Variable(variable) = self.expressions[base]
            && !(is_changed && self.is_mutable(variable))
        {
            variable
        } else {
            let variable = self.variable("record".to_owned(), base_ty.clone());
            steps.push(self.keep(variable, base));
            variable
        };
        let created = Expr::Create {
            ty: base_ty,
            variant: None,
            fields: self.with_others(fields, declared, |this| {
                Ok(this.expressions.alloc(Expr::Variable(record)))
            })?,
        };
        Ok(self.after(steps, created))
    }

    /// Adds the fields that are copied from another record.
    fn with_others(
        &mut self,
        mut fields: Vec<Field>,
        declared: &[asterion_resolve::Field],
        record: impl Fn(&mut Self) -> Result<asterion_core::ExprId, ErrorReported>,
    ) -> Result<Box<[Field]>, ErrorReported> {
        let given: Vec<_> = fields.iter().map(|field| field.name.clone()).collect();
        for field in declared {
            let name = self.code.project.text(field.name);
            if given.contains(&name) {
                continue;
            }
            let value = record(self)?;
            let value = self.expressions.alloc(Expr::Field {
                value,
                name: name.clone(),
            });
            fields.push(Field { name, value });
        }
        Ok(fields.into())
    }

    /// `order.total = 5` becomes `order = { ..order, total: 5 }`.
    // [EXP-07]
    pub(crate) fn assign(&mut self, place: ExprId, value: ExprId) -> Result<Expr, ErrorReported> {
        let (variable, path) = self.path(place)?;
        let mut steps = Vec::new();
        let (positions, mut can_change) = self.positions(&path, &mut steps)?;
        let mut old = Old {
            variable,
            positions,
        };
        if self.calculates(value) {
            if !path.is_empty() {
                old.variable = self.old(variable);
            }
            let current = self.read(place, &old)?;
            self.current.insert(place, current);
        }
        let mut value = self.expr(value)?;
        can_change |= self.can_change(value);
        // A position or the new value could change the variable, but the copy is made before
        // that.
        if can_change && !path.is_empty() && old.variable == variable {
            old.variable = self.old(variable);
        }
        if old.variable != variable {
            let current = self.expressions.alloc(Expr::Variable(variable));
            steps.insert(0, self.keep(old.variable, current));
        }
        for part in path {
            let changed = self.changed(part, &old, value)?;
            value = self.expressions.alloc(changed);
        }
        Ok(self.after(steps, Expr::Assign { variable, value }))
    }

    /// A variable for the value that another one has before an assignment.
    fn old(&mut self, variable: VariableId) -> VariableId {
        let ty = self.variables[variable].ty.clone();
        self.variable("old".to_owned(), ty)
    }

    /// Whether the new value of a place is calculated from its old one, as in `a += b`.
    // [EXP-54]
    fn calculates(&self, value: ExprId) -> bool {
        let expressions = &self.code.body.expressions;
        let asterion_resolve::Expr::Binary { left, .. } = expressions[value].content else {
            return false;
        };
        matches!(
            expressions[left].content,
            asterion_resolve::Expr::Current(_)
        )
    }

    /// Whether code could change a variable. Every call could, because a closure can share a
    /// variable with the code around it (MODE-20), so only the simplest code is known not to.
    fn can_change(&self, value: asterion_core::ExprId) -> bool {
        let simple = matches!(
            self.expressions[value],
            Expr::Literal(_) | Expr::Variable(_) | Expr::Function(_) | Expr::Value(_)
        );
        !simple
    }

    /// The variable that a place such as `order.lines[0]` starts with, and the parts of the place.
    /// The whole place comes first.
    fn path(&mut self, place: ExprId) -> Result<(VariableId, Vec<ExprId>), ErrorReported> {
        let mut path = Vec::new();
        let mut part = place;
        loop {
            let content = &self.code.body.expressions[part].content;
            if let asterion_resolve::Expr::Local(local) = *content {
                return Ok((self.known(local, self.node(part))?, path));
            }
            let (asterion_resolve::Expr::Field { value, .. }
            | asterion_resolve::Expr::Element { value, .. }
            | asterion_resolve::Expr::Index { value, .. }) = *content
            else {
                return Err(self.broken(self.node(part), "this cannot be changed"));
            };
            path.push(part);
            part = value;
        }
    }

    /// Keeps the positions in a place such as `rows[i()][j()]`, so that they are calculated once,
    /// from left to right, and before the new value. Also says whether one of them could change a
    /// variable.
    fn positions(
        &mut self,
        path: &[ExprId],
        steps: &mut Vec<Step>,
    ) -> Result<(Vec<Position>, bool), ErrorReported> {
        let mut positions = Vec::new();
        let mut can_change = false;
        for part in path.iter().rev() {
            let content = &self.code.body.expressions[*part].content;
            if let asterion_resolve::Expr::Index { position, .. } = *content {
                let ty = self.ty_of(position)?;
                let value = self.expr(position)?;
                can_change |= self.can_change(value);
                let variable = self.variable("position".to_owned(), ty);
                steps.push(self.keep(variable, value));
                positions.push(Position {
                    element: *part,
                    variable,
                });
            }
        }
        Ok((positions, can_change))
    }

    /// What contains the part `place` of a variable, with another value in this place.
    fn changed(
        &mut self,
        place: ExprId,
        old: &Old,
        value: asterion_core::ExprId,
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(place);
        let content = &self.code.body.expressions[place].content;
        if let asterion_resolve::Expr::Field {
            value: record,
            name,
        } = *content
        {
            let ty = self.ty_of(record)?;
            let definition = if let asterion_core::Ty::Named { id, .. } = ty {
                self.code.definition(id)
            } else {
                None
            };
            let Some(TypeDefinition::Record(declared)) = definition else {
                return Err(self.broken(node, "only records have fields"));
            };
            let name = self.code.project.text(name);
            let fields = self.with_others(vec![Field { name, value }], declared, |this| {
                this.read(record, old)
            })?;
            return Ok(Expr::Create {
                ty,
                variant: None,
                fields,
            });
        }
        if let asterion_resolve::Expr::Element {
            value: tuple,
            position,
        } = *content
            && let asterion_core::Ty::Tuple(parts) = self.ty_of(tuple)?
        {
            let mut changed = Vec::new();
            for index in 0..parts.len() {
                if u32::try_from(index) == Ok(position) {
                    changed.push(value);
                    continue;
                }
                let part = Expr::Element {
                    value: self.read(tuple, old)?,
                    position: index,
                };
                changed.push(self.expressions.alloc(part));
            }
            return Ok(Expr::Tuple(changed.into()));
        }
        if let asterion_resolve::Expr::Index { value: array, .. } = *content {
            let position = old.position(place);
            let position = position.ok_or_else(|| self.broken(node, NO_POSITION))?;
            let position = self.expressions.alloc(Expr::Variable(position));
            let arguments = vec![self.read(array, old)?, position, value];
            return Ok(Expr::BuiltIn {
                function: BuiltIn::ArrayWith,
                arguments: self.with_place(place, arguments),
                effects: Effects::none(),
            });
        }
        Err(self.broken(node, "this cannot be changed"))
    }

    /// Reads a place such as `order.lines` from the old value of the variable.
    fn read(&mut self, place: ExprId, old: &Old) -> Result<asterion_core::ExprId, ErrorReported> {
        let content = &self.code.body.expressions[place].content;
        let expr = if let asterion_resolve::Expr::Field { value, name } = *content {
            Expr::Field {
                value: self.read(value, old)?,
                name: self.code.project.text(name),
            }
        } else if let asterion_resolve::Expr::Element { value, position } = *content {
            let position = usize::try_from(position);
            Expr::Element {
                value: self.read(value, old)?,
                position: position
                    .map_err(|_| self.broken(self.node(place), "this tuple is too long"))?,
            }
        } else if let asterion_resolve::Expr::Index { value, .. } = *content {
            let position = old.position(place);
            let node = self.node(place);
            let position = position.ok_or_else(|| self.broken(node, NO_POSITION))?;
            let position = self.expressions.alloc(Expr::Variable(position));
            let arguments = vec![self.read(value, old)?, position];
            Expr::BuiltIn {
                function: BuiltIn::ArrayElement,
                arguments: self.with_place(place, arguments),
                effects: Effects::none(),
            }
        } else {
            Expr::Variable(old.variable)
        };
        Ok(self.expressions.alloc(expr))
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
        let ty = self.ty_of(id)?;
        let elements = elements.iter().map(|element| self.expr(*element));
        let elements = elements.collect::<Result<_, _>>()?;
        if let asterion_core::Ty::Array(_) = ty {
            return Ok(Expr::Array { ty, elements });
        }
        let rest = rest.map(|rest| self.expr(rest)).transpose()?;
        Ok(Expr::List { ty, elements, rest })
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
