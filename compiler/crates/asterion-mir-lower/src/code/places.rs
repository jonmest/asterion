//! Places: a `mut` variable, or an array or record inside of it, that a step changes in place
//! (decision 0022).
//!
//! The runtime library changes an array in place if its reference count is one. In a step such as
//! `state = { state with items: state.items.push(x) }`, the old record has a reference until the
//! step ends, and so has the cell of a variable that closures or clauses share. So right before the
//! change, `ast_empty_place` takes the array out of its place, if nothing else can reach that
//! place, and leaves an empty array there. Then only a function of the runtime library runs that
//! cannot fail, and after it nothing that can fail or leave the step, as the pass of Core made
//! sure. So no code sees the empty array.
//!
//! A step keeps the old record or a part of it in variables that stand for a place (`Holds::Place`).
//! They get no local, because it would be one more reference: each use reads the place again.

use asterion_abi::{PlaceStep, RuntimeFunction};
use asterion_core::{BuiltIn, Expr, ExprId, Holds, Pattern, Step, Ty, VariableId};
use asterion_mir::{LocalId, Value};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};

/// A `mut` variable or something inside of it.
pub(crate) struct Place {
    variable: VariableId,
    /// The type of what is there.
    ty: Ty,
    /// The way from the value of the variable.
    steps: Vec<PlaceStep>,
    /// The position of the element on the way, if there is one.
    position: Option<LocalId>,
}

impl Lowering<'_, '_> {
    /// The place that an expression reads, or `None` if it is not one. It gives no code other than
    /// that for the position of an element.
    pub(crate) fn place(&mut self, id: ExprId) -> Lowered<Option<Place>> {
        let expression = &self.body.expressions[id];
        if let Expr::Variable(variable) = expression {
            return self.place_of_variable(*variable);
        }
        if let Expr::Field { value, name } = expression {
            let Some(mut place) = self.place(*value)? else {
                return Ok(None);
            };
            let layout = self.context.fields_of(&place.ty, None)?;
            let (position, ty) = layout.field(name)?;
            place.steps.push(PlaceStep::Field(position));
            place.ty = ty;
            return Ok(Some(place));
        }
        if let Expr::BuiltIn {
            function: BuiltIn::ArrayElement,
            arguments,
            ..
        } = expression
            && let [array, position, ..] = arguments.as_ref()
        {
            return self.place_of_element(*array, *position);
        }
        Ok(None)
    }

    fn place_of_variable(&mut self, variable: VariableId) -> Lowered<Option<Place>> {
        if let Some(from) = self.places.get(&variable).copied() {
            return self.place(from);
        }
        let declared = &self.body.variables[variable];
        Ok(declared.is_mutable.then(|| Place {
            variable,
            ty: declared.ty.clone(),
            steps: Vec::new(),
            position: None,
        }))
    }

    fn place_of_element(&mut self, array: ExprId, position: ExprId) -> Lowered<Option<Place>> {
        let place = self.place(array)?;
        // The word for the way has room for one position.
        let Some(mut place) = place.filter(|place| place.position.is_none()) else {
            return Ok(None);
        };
        let Ty::Array(element) = place.ty else {
            return Err(Problem::Broken(
                "an element of something else than an array",
            ));
        };
        place.ty = *element;
        place.position = Some(self.expression(position)?.local);
        place.steps.push(PlaceStep::Element);
        Ok(Some(place))
    }

    /// Whether a step gives its value to a variable that stands for a place, which this notes. The
    /// value is only computed if it can panic, because it reads an element.
    pub(crate) fn place_step(&mut self, step: Step) -> Lowered<bool> {
        let body = self.body;
        let Pattern::Variable(variable, None) = body.patterns[step.pattern] else {
            return Ok(false);
        };
        if body.variables[variable].holds != Holds::Place {
            return Ok(false);
        }
        if let Expr::BuiltIn { .. } = body.expressions[step.value] {
            self.expression(step.value)?;
        }
        self.places.insert(variable, step.value);
        Ok(true)
    }

    /// The value of a variable that stands for a place, or `None` if it is another one.
    pub(crate) fn read_place(&mut self, variable: VariableId) -> Lowered<Option<Valued>> {
        let Some(from) = self.places.get(&variable).copied() else {
            return Ok(None);
        };
        let place = self.place(from)?;
        let place = place.ok_or(Problem::Broken("a place that is not one"))?;
        let name = self.body.variables[variable].name.clone();
        let mut value = self.read(place.variable)?.local;
        for step in place.steps {
            let read = match step {
                PlaceStep::Field(field) => Value::Field(value, field),
                PlaceStep::Element => {
                    let position = place.position;
                    let position = position.ok_or(Problem::Broken("an element of nothing"))?;
                    Value::Element(value, position)
                }
                PlaceStep::Cell => return Err(Problem::Broken("a cell inside of a value")),
            };
            // A place and what is around it are records and arrays, so they are all objects.
            value = self.assign(&name, place.ty.clone(), read)?.local;
        }
        Ok(Some(Valued {
            local: value,
            ty: place.ty,
        }))
    }

    /// Whether an expression reads a whole `mut` variable.
    pub(crate) fn is_variable(&mut self, id: ExprId) -> Lowered<bool> {
        let place = self.place(id)?;
        Ok(place.is_some_and(|place| place.steps.is_empty()))
    }

    /// The value of a `mut` variable that an expression reads: the local of the variable itself, so
    /// that its reference is the only one if nothing else has the value, or what is in its cell.
    pub(crate) fn owned_variable(&mut self, id: ExprId) -> Lowered<Valued> {
        let place = self.place(id)?;
        let place = place.ok_or(Problem::Broken("a variable that is not one"))?;
        if self.is_cell(place.variable) {
            return self.read(place.variable);
        }
        let local = self.variable(place.variable)?;
        Ok(Valued {
            local,
            ty: place.ty,
        })
    }

    /// Takes the array that an expression read out of its place, right before the change.
    pub(crate) fn empty_place(&mut self, id: ExprId) -> Lowered<()> {
        let Some(place) = self.place(id)? else {
            return Ok(());
        };
        let mut steps = place.steps;
        if self.is_cell(place.variable) {
            steps.insert(0, PlaceStep::Cell);
        }
        let Some(path) = PlaceStep::path(&steps).filter(|_| !steps.is_empty()) else {
            return Ok(());
        };
        let object = self.variable(place.variable)?;
        let path = self.number(Ty::Unit, path)?.local;
        let position = match place.position {
            Some(position) => position,
            None => self.number(Ty::Unit, 0)?.local,
        };
        let arguments = vec![object, path, position];
        let emptied = Value::Runtime(RuntimeFunction::EmptyPlace, arguments);
        self.assign("emptied", Ty::Unit, emptied)?;
        Ok(())
    }
}
