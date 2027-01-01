//! Lowers lists written out, patterns of arrays, and the built-in functions of arrays.
//!
//! The changes in place of decision 0022 need no notes here: the runtime library changes an array
//! in place if its reference count is one. So the array of a `mut` variable goes to the `_owned`
//! functions straight from the variable, without a copy of the reference that would make the
//! count two, and one inside of the variable is taken out of its place first (`places.rs`).
//! `array_share` and `array_release` do nothing, and the `_held` functions do what the `_owned`
//! ones do, with the array that they are given.

use asterion_abi::{NumberType, ORDER_ITSELF, RuntimeFunction};
use asterion_core::{BuiltIn, Expr, ExprId, Integer, Length, PatternId, Ty};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use asterion_mir::{Block, LabelId, LocalId, Statement};
use asterion_mir::{Compared, Comparison, StaticField, Value};

/// A built-in function that makes an array from another with a function of the runtime library.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Change {
    /// The function of the runtime library.
    pub(crate) runtime: RuntimeFunction,
    /// How the array reaches it.
    pub(crate) reached: Reached,
    /// What it needs after the arguments of the built-in function.
    pub(crate) extra: Extra,
}

/// What a function of the runtime library needs after the arguments of the built-in function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Extra {
    /// Nothing.
    Nothing,
    /// Whether the elements are objects.
    Objects,
    /// Nothing, but the position is checked first, and the place in the code is only for that.
    Position,
}

/// How a function of the runtime library compares two values.
pub(crate) struct Compares {
    /// The closure, the evidence for `Ord`, or an object that describes the order.
    pub(crate) function: LocalId,
    /// The position of the variant `Greater` in bits 0 to 15, and above them the position of `compare` in
    /// the evidence, counted from 1, or 0 for a closure, or `ORDER_ITSELF`.
    pub(crate) how: LocalId,
}

/// How the array of a built-in function reaches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reached {
    /// As any other argument.
    Shared,
    /// Straight from a `mut` variable or a place inside of one, to be changed in place.
    Owned,
    /// The same, after an outer array, which the native target does not need.
    Held,
}

/// How many elements of an array that is written out are held at once.
const PART: usize = 64;

impl Lowering<'_, '_> {
    /// `[a, b]`. A long one is made in parts, because the time that it takes to compile a function grows
    /// with the values that it holds at once.
    pub(super) fn array(&mut self, ty: &Ty, elements: &[ExprId]) -> Lowered<Valued> {
        if let Some(constant) = self.constant_array(ty, elements)? {
            return Ok(constant);
        }
        let mut parts = elements.chunks(PART);
        let mut array = self.array_of(ty, parts.next().unwrap_or_default())?;
        for part in parts {
            let part = self.array_of(ty, part)?;
            let objects = self.holds_objects(&element_type(ty)?)?;
            let arguments = vec![array.local, part.local, objects];
            let longer = Value::Runtime(RuntimeFunction::ArrayConcatOwned, arguments);
            array = self.assign("array", ty.clone(), longer)?;
        }
        Ok(array)
    }

    fn array_of(&mut self, ty: &Ty, elements: &[ExprId]) -> Lowered<Valued> {
        let mut locals = Vec::new();
        for element in elements {
            let constant = self.constant_object(*element)?;
            locals.push(match constant {
                Some(constant) => constant.local,
                None => self.expression(*element)?.local,
            });
        }
        self.assign("array", ty.clone(), Value::Array(locals))
    }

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
        use Extra::{Nothing, Objects, Position};
        use Reached::{Held, Owned, Shared};
        use RuntimeFunction as Runtime;
        let (runtime, reached, extra) = match (function, arguments) {
            (BuiltIn::ArrayPush, _) => (Runtime::ArrayPushOwned, Shared, Objects),
            (BuiltIn::ArrayGrow | BuiltIn::ArrayPushOwned, _) => {
                (Runtime::ArrayPushOwned, Owned, Objects)
            }
            (BuiltIn::ArrayPushHeld, _) => (Runtime::ArrayPushOwned, Held, Objects),
            (BuiltIn::ArrayConcat, _) => (Runtime::ArrayConcatOwned, Shared, Objects),
            (BuiltIn::ArrayConcatOwned, _) => (Runtime::ArrayConcatOwned, Owned, Objects),
            (BuiltIn::ArrayConcatHeld, _) => (Runtime::ArrayConcatOwned, Held, Objects),
            (BuiltIn::ArrayWith, _) => (Runtime::ArrayWithOwned, Shared, Position),
            (BuiltIn::ArrayWithOwned, _) => (Runtime::ArrayWithOwned, Owned, Position),
            (BuiltIn::ArrayWithHeld, _) => (Runtime::ArrayWithOwned, Held, Position),
            (BuiltIn::ArrayTake, _) => (Runtime::ArrayTakeOwned, Shared, Objects),
            (BuiltIn::ArrayTakeOwned, _) => (Runtime::ArrayTakeOwned, Owned, Objects),
            (BuiltIn::ArrayReverse, _) => (Runtime::ArrayReverse, Shared, Nothing),
            (BuiltIn::ArraySlice, _) => (Runtime::ArraySliceOwned, Shared, Objects),
            (BuiltIn::ArraySortBy, _) => return Some(self.sorted(arguments)),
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

    /// A new array from another, with a function of the runtime library. One that changes the array takes it over,
    /// and changes the array itself if nothing else refers to it then.
    pub(crate) fn changed_array(
        &mut self,
        change: Change,
        arguments: &[ExprId],
    ) -> Lowered<Valued> {
        let arguments = match change.reached {
            Reached::Shared | Reached::Owned => arguments,
            // The outer array is a variable.
            Reached::Held => arguments.get(1..).ok_or_else(arity)?,
        };
        let (first, rest) = arguments.split_first().ok_or_else(arity)?;
        let (array, others) = self.changed_and_others(change.reached, *first, rest)?;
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
        }
        if change.reached != Reached::Shared {
            self.empty_place(*first)?;
        }
        let value = Value::Runtime(change.runtime, values);
        self.assign("array", array.ty, value)
    }

    /// The value that a function of the runtime library changes, and its other arguments, in their order.
    pub(crate) fn changed_and_others(
        &mut self,
        reached: Reached,
        first: ExprId,
        rest: &[ExprId],
    ) -> Lowered<(Valued, Vec<Valued>)> {
        // The other arguments may change an array inside of the variable, which has to be the only
        // one with a reference to its value then. They do not change the variable itself.
        let early = if reached == Reached::Owned && self.is_variable(first)? {
            None
        } else {
            Some(self.expression(first)?)
        };
        let mut others = Vec::new();
        for argument in rest {
            others.push(self.expression(*argument)?);
        }
        let changed = match early {
            Some(changed) => changed,
            None => self.owned_variable(first)?,
        };
        Ok((changed, others))
    }

    /// `array_places(keys, compare, descending)`
    pub(crate) fn places_of(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [keys, compare, descending] = arguments else {
            return Err(arity());
        };
        let keys = self.expression(*keys)?;
        let compares = self.compares(*compare, &element_type(&keys.ty)?)?;
        let descending = self.expression(*descending)?;
        let locals = vec![
            keys.local,
            compares.function,
            descending.local,
            compares.how,
        ];
        let ty = Ty::Array(Box::new(Ty::Integer(Integer::Usize)));
        self.assign(
            "places",
            ty,
            Value::Runtime(RuntimeFunction::ArrayPlaces, locals),
        )
    }

    /// `array_sort_by(items, compare)`
    fn sorted(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [items, compare] = arguments else {
            return Err(arity());
        };
        let items = self.expression(*items)?;
        let compares = self.compares(*compare, &element_type(&items.ty)?)?;
        let locals = vec![items.local, compares.function, compares.how];
        self.assign(
            "sorted",
            items.ty,
            Value::Runtime(RuntimeFunction::ArraySortBy, locals),
        )
    }

    /// The function that compares two values, for a function of the runtime library. `compare` of `Ord`
    /// for a type parameter would be a new closure around the evidence, so the runtime library gets the
    /// evidence itself, and can see whether it is that of numbers or texts (decision 0079). For a type whose order
    /// it can follow, it gets that order (decision 0129). `of` is the type of the values.
    pub(crate) fn compares(&mut self, compare: ExprId, of: &Ty) -> Lowered<Compares> {
        let body = self.body;
        if let Expr::Function(used) = &body.expressions[compare]
            && self.context.is_compare_of(of, used.function)
            && let Some(StaticField::Static(order)) = self.context.known_order(of)?
        {
            let order = self.assign("order", Ty::Unit, Value::Static(order))?;
            return Ok(Compares {
                function: order.local,
                how: self.number(Ty::Unit, ORDER_ITSELF << 16)?.local,
            });
        }
        if let Expr::Function(used) = &body.expressions[compare]
            && used.member.is_some()
            && let [evidence] = self.member_hidden(used)?[..]
        {
            let (_, position) = self.context.member(used.function)?;
            let position = u64::try_from(position).map_err(|_| arity())?;
            let greater = self.greater(&self.result_type(used)?)?;
            let how = greater | position.saturating_add(1) << 16;
            return Ok(Compares {
                function: evidence,
                how: self.number(Ty::Unit, how)?.local,
            });
        }
        let function = self.expression(compare)?;
        let Ty::Function { result, .. } = &function.ty else {
            return Err(Problem::Broken(
                "an order from something that is not a function",
            ));
        };
        let greater = self.greater(result)?;
        Ok(Compares {
            function: function.local,
            how: self.number(Ty::Unit, greater)?.local,
        })
    }

    /// The position of the variant `Greater` of `Ordering`.
    fn greater(&self, ordering: &Ty) -> Lowered<u64> {
        let greater = self.context.fields_of(ordering, Some("Greater"))?;
        Ok(u64::from(greater.tag))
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
                _ => Err(Problem::Broken("a pattern of an array that may not match")),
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
pub(crate) fn element_type(ty: &Ty) -> Lowered<Ty> {
    let Ty::Array(element) = ty else {
        return Err(Problem::Broken("an array that is not one"));
    };
    Ok((**element).clone())
}

/// The error for a built-in function with other arguments than it has.
fn arity() -> Problem {
    Problem::Broken("a built-in function of arrays with other arguments")
}
