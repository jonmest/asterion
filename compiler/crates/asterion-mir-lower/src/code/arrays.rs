//! Lowers lists written out, patterns of arrays, and the built-in functions of arrays.
//!
//! The changes in place of decision 0022 need no notes here: the runtime library changes an array
//! in place if its reference count is one. So the array of a `mut` variable goes to the `_owned`
//! functions straight from the variable, without a copy of the reference that would make the
//! count two. A variable that closures or clauses share is in a cell, which gives the array away
//! for the change and gets the new one after it. `array_share` and `array_release` do nothing, and the `_held` functions do what the
//! `_owned` ones do, with the array that they are given.

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_core::{BuiltIn, Expr, ExprId, Integer, Length, Pattern, PatternId, Ty, VariableId};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use asterion_mir::{Block, LabelId, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Value};

/// A built-in function that makes an array from another with a function of the runtime library.
#[derive(Debug, Clone, Copy)]
struct Change {
    /// The function of the runtime library.
    runtime: RuntimeFunction,
    /// How the array reaches it.
    reached: Reached,
    /// What it needs after the arguments of the built-in function.
    extra: Extra,
}

/// What a function of the runtime library needs after the arguments of the built-in function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Extra {
    /// Nothing.
    Nothing,
    /// Whether the elements are objects.
    Objects,
    /// Nothing, but the position is checked first, and the place in the code is only for that.
    Position,
    /// The position of the variant `Greater` of `Ordering`.
    Greater,
}

/// How the array of a built-in function reaches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reached {
    /// As any other argument.
    Shared,
    /// Straight from a `mut` variable, if it is one, to be changed in place.
    Owned,
    /// After an outer array, which the native target does not need.
    Held,
}

impl Lowering<'_, '_> {
    /// `[a, b, ..rest]` as a list: a `Link` for each element, and then the rest or `Empty`.
    pub(crate) fn list(
        &mut self,
        ty: &Ty,
        elements: &[ExprId],
        rest: Option<ExprId>,
    ) -> Lowered<Valued> {
        let mut values = Vec::new();
        for element in elements {
            values.push(self.expression(*element)?.local);
        }
        let mut list = if let Some(rest) = rest {
            self.expression(rest)?.local
        } else {
            let tag = self.context.fields_of(ty, Some("Empty"))?.tag;
            let empty = self.context.empty_variant(tag)?;
            self.assign("list", ty.clone(), Value::Static(empty))?.local
        };
        let link = self.context.fields_of(ty, Some("Link"))?.tag;
        for value in values.into_iter().rev() {
            let fields = vec![value, list];
            let linked = Value::New { tag: link, fields };
            list = self.assign("list", ty.clone(), linked)?.local;
        }
        Ok(Valued {
            local: list,
            ty: ty.clone(),
        })
    }

    /// A built-in function of arrays, or `None` for another function.
    pub(crate) fn array_built_in(
        &mut self,
        function: BuiltIn,
        arguments: &[ExprId],
    ) -> Option<Lowered<Valued>> {
        use Extra::{Greater, Nothing, Objects, Position};
        use Reached::{Held, Owned, Shared};
        use RuntimeFunction as Runtime;
        let (runtime, reached, extra) = match (function, arguments) {
            (BuiltIn::ArrayPush, _) => (Runtime::ArrayPush, Shared, Objects),
            (BuiltIn::ArrayGrow | BuiltIn::ArrayPushOwned, _) => {
                (Runtime::ArrayPushOwned, Owned, Objects)
            }
            (BuiltIn::ArrayPushHeld, _) => (Runtime::ArrayPushOwned, Held, Objects),
            (BuiltIn::ArrayConcat, _) => (Runtime::ArrayConcat, Shared, Objects),
            (BuiltIn::ArrayConcatOwned, _) => (Runtime::ArrayConcatOwned, Owned, Objects),
            (BuiltIn::ArrayConcatHeld, _) => (Runtime::ArrayConcatOwned, Held, Objects),
            (BuiltIn::ArrayWith, _) => (Runtime::ArrayWith, Shared, Position),
            (BuiltIn::ArrayWithOwned, _) => (Runtime::ArrayWithOwned, Owned, Position),
            (BuiltIn::ArrayWithHeld, _) => (Runtime::ArrayWithOwned, Held, Position),
            (BuiltIn::ArrayTake, _) => (Runtime::ArrayTake, Shared, Nothing),
            (BuiltIn::ArrayTakeOwned, _) => (Runtime::ArrayTakeOwned, Owned, Nothing),
            (BuiltIn::ArrayReverse, _) => (Runtime::ArrayReverse, Shared, Nothing),
            (BuiltIn::ArraySlice, _) => (Runtime::ArraySlice, Shared, Nothing),
            (BuiltIn::ArraySortBy, _) => (Runtime::ArraySortBy, Shared, Greater),
            (BuiltIn::ArrayFromList, [list]) => return Some(self.array_of_list(*list)),
            (BuiltIn::ArrayElement, _) => return Some(self.element_at(arguments)),
            // They give back the array itself.
            (BuiltIn::ArrayShare | BuiltIn::ArrayRelease, [array]) => {
                return Some(self.expression(*array));
            }
            _ => return None,
        };
        let change = Change {
            runtime,
            reached,
            extra,
        };
        Some(self.changed_array(change, arguments))
    }

    /// A new array from another, with a function of the runtime library.
    fn changed_array(&mut self, change: Change, arguments: &[ExprId]) -> Lowered<Valued> {
        let arguments = match change.reached {
            Reached::Shared | Reached::Owned => arguments,
            Reached::Held => {
                let (outer, rest) = arguments.split_first().ok_or_else(arity)?;
                self.expression(*outer)?;
                rest
            }
        };
        let (first, rest) = arguments.split_first().ok_or_else(arity)?;
        let array = match change.reached {
            Reached::Owned => self.owned_array(*first)?,
            Reached::Shared | Reached::Held => self.expression(*first)?,
        };
        let mut others = Vec::new();
        for argument in rest {
            others.push(self.expression(*argument)?);
        }
        let mut values = vec![array.local];
        values.extend(others.iter().map(|other| other.local));
        match change.extra {
            Extra::Nothing => {}
            Extra::Objects => values.push(self.holds_objects(&element_type(&array.ty)?)?),
            Extra::Position => {
                let place = match values.len() {
                    3 => None,
                    4 => values.pop(),
                    _ => return Err(arity()),
                };
                self.check_position(&values, place)?;
            }
            Extra::Greater => values.push(self.greater(others.first())?),
        }
        if change.reached == Reached::Owned {
            self.empty_cell(*first)?;
        }
        let value = Value::Runtime(change.runtime, values);
        self.assign("array", array.ty, value)
    }

    /// Takes the array of an `_owned` function out of the cell of its variable, if it is in one, so
    /// that the reference that was read is the only one. The variable gets its new array right after
    /// the function of the runtime library, which cannot fail, so no code sees the cell without it.
    fn empty_cell(&mut self, argument: ExprId) -> Lowered<()> {
        let Some(variable) = self.changed_variable(argument) else {
            return Ok(());
        };
        let ty = self.body.variables[variable].ty.clone();
        let empty = self.assign("empty", ty, Value::Array(Vec::new()))?.local;
        let object = self.variable(variable)?;
        self.emit(Statement::SetField {
            object,
            field: 0,
            value: empty,
        });
        Ok(())
    }

    /// The variable in a cell that an `_owned` function changes: its argument, or for `items[i] = x`
    /// the variable that the argument is a copy of, made before the position and the new value.
    fn changed_variable(&self, argument: ExprId) -> Option<VariableId> {
        let body = self.body;
        let Expr::Variable(read) = body.expressions[argument] else {
            return None;
        };
        let is_changed = |variable| body.variables[variable].is_mutable && self.is_cell(variable);
        if !self.has_cells() || is_changed(read) {
            return Some(read).filter(|read| is_changed(*read));
        }
        let steps = body.expressions.iter().filter_map(|(_, code)| {
            let Expr::Block { steps, .. } = code else {
                return None;
            };
            Some(steps)
        });
        let made = steps.flatten().find_map(|step| {
            let is_made = body.patterns[step.pattern] == Pattern::Variable(read, None);
            is_made.then_some(step.value)
        });
        let Expr::Variable(from) = body.expressions[made?] else {
            return None;
        };
        is_changed(from).then_some(from)
    }

    /// The array of an `_owned` function: the local of a `mut` variable itself, as `read` finds
    /// it but without the copy, so that the reference of the variable is the only one if nothing
    /// else has the array.
    fn owned_array(&mut self, argument: ExprId) -> Lowered<Valued> {
        let body = self.body;
        if let Expr::Variable(variable) = &body.expressions[argument] {
            let declared = &body.variables[*variable];
            // A variable in a cell is read from the cell, which `empty_cell` then empties.
            if declared.is_mutable && !self.is_cell(*variable) {
                let local = self.variable(*variable)?;
                let ty = declared.ty.clone();
                return Ok(Valued { local, ty });
            }
        }
        self.expression(argument)
    }

    /// An array with the elements of a list.
    fn array_of_list(&mut self, list: ExprId) -> Lowered<Valued> {
        let list = self.expression(list)?;
        let layout = self.context.fields_of(&list.ty, Some("Link"))?;
        let (_, element) = layout.field("_0")?;
        let link = self.number(Ty::Unit, u64::from(layout.tag))?;
        let objects = self.holds_objects(&element)?;
        let arguments = vec![list.local, link.local, objects];
        let value = Value::Runtime(RuntimeFunction::ArrayFromList, arguments);
        self.assign("array", Ty::Array(Box::new(element)), value)
    }

    /// 1 if values of a type are objects, otherwise 0.
    pub(crate) fn holds_objects(&mut self, ty: &Ty) -> Lowered<LocalId> {
        let bit = self.context.type_bit(ty, &self.scope)?;
        Ok(self
            .assign("objects", Ty::Unit, Value::Types(vec![bit]))?
            .local)
    }

    /// The position of the variant `Greater` of the `Ordering` that a closure gives back.
    fn greater(&mut self, compare: Option<&Valued>) -> Lowered<LocalId> {
        let compare = compare.ok_or_else(arity)?;
        let Ty::Function { result, .. } = &compare.ty else {
            return Err(Problem::Broken(
                "an order from something that is not a function",
            ));
        };
        let tag = self.context.fields_of(result, Some("Greater"))?.tag;
        Ok(self.number(Ty::Unit, u64::from(tag))?.local)
    }

    /// The element at a position of an array, which panics if there is none (EXP-42).
    fn element_at(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.expression(*argument)?);
        }
        let array = values.first().ok_or_else(arity)?;
        let element = element_type(&array.ty)?;
        let (array, position) = (array.local, values.get(1).ok_or_else(arity)?.local);
        let locals: Vec<LocalId> = values.iter().map(|value| value.local).collect();
        let place = match locals.as_slice() {
            [_, _] => None,
            [_, _, place] => Some(*place),
            _ => return Err(arity()),
        };
        self.check_position(&locals, place)?;
        self.assign("element", element, Value::Element(array, position))
    }

    /// Panics unless the array that comes first in `values` has an element at the position that
    /// comes second, with the place in the code for the message (EXP-42).
    fn check_position(&mut self, values: &[LocalId], place: Option<LocalId>) -> Lowered<()> {
        let [array, position, ..] = values else {
            return Err(arity());
        };
        let (array, position) = (*array, *position);
        let usize = Ty::Integer(Integer::Usize);
        let length = self.assign("length", usize, Value::Length(array))?;
        let inside = Value::Compare {
            operator: Comparison::Less,
            compared: Compared::Number(NumberType::Usize),
            left: position,
            right: length.local,
        };
        let inside = self.assign("inside", Ty::Bool, inside)?;
        let (outside, ()) = self.block(|this| {
            let place = match place {
                Some(place) => place,
                None => this.number(Ty::Unit, 0)?.local,
            };
            let arguments = vec![position, length.local, place];
            let none = Value::Runtime(RuntimeFunction::NoElement, arguments);
            this.assign("none", Ty::Never, none)?;
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: inside.local,
            then: Block::default(),
            otherwise: outside,
        });
        Ok(())
    }

    /// Leaves `fail` unless an array has as many elements as a pattern says, and then tests the
    /// patterns of its first elements.
    pub(crate) fn test_array(
        &mut self,
        elements: &[PatternId],
        length: Length,
        value: &Valued,
        fail: Option<LabelId>,
    ) -> Lowered<()> {
        let element = element_type(&value.ty)?;
        let usize = Ty::Integer(Integer::Usize);
        let Some(fail) = fail else {
            return match (elements, length) {
                ([], Length::SameOrMore) => Ok(()),
                _ => Err(Problem::Broken("a pattern of an array that may not fit")),
            };
        };
        let count = u64::try_from(elements.len()).map_err(|_| arity())?;
        let expected = self.number(usize.clone(), count)?;
        let actual = self.assign("length", usize.clone(), Value::Length(value.local))?;
        let operator = match length {
            Length::Same => Comparison::Equal,
            Length::SameOrMore => Comparison::GreaterOrEqual,
        };
        let fits = Value::Compare {
            operator,
            compared: Compared::Number(NumberType::Usize),
            left: actual.local,
            right: expected.local,
        };
        let fits = self.assign("fits", Ty::Bool, fits)?;
        self.leave_unless(fits.local, fail);
        for (position, pattern) in (0..).zip(elements) {
            let position = self.number(usize.clone(), position)?;
            let at = Value::Element(value.local, position.local);
            let part = self.assign("element", element.clone(), at)?;
            self.test_pattern(*pattern, &part, Some(fail))?;
        }
        Ok(())
    }
}

/// The type of the elements of an array.
fn element_type(ty: &Ty) -> Lowered<Ty> {
    let Ty::Array(element) = ty else {
        return Err(Problem::Broken("an array that is not one"));
    };
    Ok((**element).clone())
}

/// The error for a built-in function with other arguments than it has.
fn arity() -> Problem {
    Problem::Broken("a built-in function of arrays with other arguments")
}
