//! Lowers lists written out, patterns of arrays, and the built-in functions of arrays.
//!
//! The changes in place of decision 0022 need no notes here: the runtime library changes an array
//! in place if its reference count is one. So the array of a `mut` variable goes to the `_owned`
//! functions straight from the variable, without a copy of the reference that would make the
//! count two, and one inside of the variable is taken out of its place first (`places.rs`).
//! `array_share` and `array_release` do nothing, and the `_held` functions do what the `_owned`
//! ones do, with the array that they are given.

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_core::{BuiltIn, CollectionOperation, ExprId, Integer, Length, PatternId, Ty};

use crate::code::function::{Lowering, Valued};

use crate::problem::{Lowered, Problem};
use asterion_mir::{Block, LabelId, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Value};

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
        let element = element_type(ty)?;
        let wide = self.flat_words(&element)?.is_some();
        if !wide && let Some(constant) = self.constant_array(ty, elements)? {
            return Ok(constant);
        }
        let mut parts = elements.chunks(PART);
        let mut array = self.array_of(ty, parts.next().unwrap_or_default())?;
        for part in parts {
            let part = self.array_of(ty, part)?;
            let array_local = array.local()?;
            let part_local = part.local()?;
            let longer = if wide {
                Value::Runtime(
                    RuntimeFunction::ArrayConcatOwnedWide,
                    vec![array_local, part_local],
                )
            } else {
                let objects = self.holds_objects(&element)?;
                Value::Runtime(
                    RuntimeFunction::ArrayConcatOwned,
                    vec![array_local, part_local, objects],
                )
            };
            array = self.assign("array", ty.clone(), longer)?;
        }
        Ok(array)
    }

    fn array_of(&mut self, ty: &Ty, elements: &[ExprId]) -> Lowered<Valued> {
        let element = element_type(ty)?;
        let wide = self.flat_words(&element)?.is_some();
        let mut locals = Vec::new();
        for element in elements {
            let constant = self.constant_object(*element)?;
            let value = match constant {
                Some(constant) => constant,
                None => self.expression(*element)?,
            };
            if wide {
                locals.extend(value.locals());
            } else {
                locals.push(self.one(&value)?);
            }
        }
        let value = if wide {
            Value::ArrayWide {
                words: 2,
                elements: locals,
            }
        } else {
            Value::Array(locals)
        };
        self.assign("array", ty.clone(), value)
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
            values.push(self.expression(*element)?);
        }
        let mut list = if let Some(rest) = rest {
            let rest = self.expression(rest)?;
            self.one(&rest)?
        } else {
            let tag = self.context.fields_of(ty, Some("Empty"))?.tag;
            let empty = self.context.empty_variant(tag)?;
            let empty = self.assign("list", ty.clone(), Value::Static(empty))?;
            empty.local()?
        };
        let link = self.context.fields_of(ty, Some("Link"))?.tag;
        for value in values.into_iter().rev() {
            let mut fields = value.locals();
            fields.push(list);
            let linked = Value::New { tag: link, fields };
            let assigned = self.assign("list", ty.clone(), linked)?;
            list = self.one(&assigned)?;
        }
        Ok(Valued::one(list, ty.clone()))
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
            (BuiltIn::ArrayConcatRange, _) => (Runtime::ArrayConcatRangeOwned, Owned, Objects),
            (BuiltIn::ArrayConcatHeld, _) => (Runtime::ArrayConcatOwned, Held, Objects),
            (BuiltIn::ArrayWith, _) => (Runtime::ArrayWithOwned, Shared, Position),
            (BuiltIn::ArrayWithOwned, _) => (Runtime::ArrayWithOwned, Owned, Position),
            (BuiltIn::ArrayWithHeld, _) => (Runtime::ArrayWithOwned, Held, Position),
            (BuiltIn::ArrayTake, _) => (Runtime::ArrayTakeOwned, Shared, Objects),
            (BuiltIn::ArrayTakeOwned, _) => (Runtime::ArrayTakeOwned, Owned, Objects),
            (BuiltIn::ArrayReverse, _) => (Runtime::ArrayReverse, Shared, Nothing),
            (BuiltIn::ArraySlice, _) => (Runtime::ArraySliceOwned, Shared, Objects),
            (BuiltIn::ArraySortBy, _) => return Some(self.sorted(arguments)),
            (BuiltIn::Collection(CollectionOperation::ArraySortByOwned), _) => {
                return Some(self.sorted_owned(arguments));
            }
            (BuiltIn::Collection(CollectionOperation::ArraySortByKeys), _) => {
                return Some(self.sorted_by_keys(arguments));
            }
            (BuiltIn::Collection(CollectionOperation::ArraySortByKeysOwned), _) => {
                return Some(self.sorted_by_keys_owned(arguments));
            }
            (BuiltIn::ArrayFromList, [list]) => return Some(self.array_of_list(*list, false)),
            (BuiltIn::ArrayFromListReversed, [list]) => {
                return Some(self.array_of_list(*list, true));
            }
            (BuiltIn::ArrayFlatten, _) => return Some(self.flatten(arguments)),
            (BuiltIn::ArrayRepeat, [item, count]) => return Some(self.repeated(*item, *count)),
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

    /// An array with the elements of a list, in its order or from its end.
    fn array_of_list(&mut self, list: ExprId, reversed: bool) -> Lowered<Valued> {
        let list = self.expression(list)?;
        let layout = self.context.fields_of(&list.ty, Some("Link"))?;
        let (_, element) = layout.field("_0")?;
        let link = self.number(Ty::Unit, u64::from(layout.tag))?;
        let list_local = self.one(&list)?;
        let link_local = self.one(&link)?;
        let value = if self.flat_words(&element)?.is_some() {
            let runtime = if reversed {
                RuntimeFunction::ArrayFromListReversedWide
            } else {
                RuntimeFunction::ArrayFromListWide
            };
            Value::Runtime(runtime, vec![list_local, link_local])
        } else {
            let objects = self.holds_objects(&element)?;
            let runtime = if reversed {
                RuntimeFunction::ArrayFromListReversed
            } else {
                RuntimeFunction::ArrayFromList
            };
            Value::Runtime(runtime, vec![list_local, link_local, objects])
        };
        self.assign("array", Ty::Array(Box::new(element)), value)
    }

    /// An array with the elements of all arrays in an array, one after the other.
    fn flatten(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [items] = arguments else {
            return Err(arity());
        };
        let items = self.expression(*items)?;
        let Ty::Array(inner) = &items.ty else {
            return Err(arity());
        };
        let Ty::Array(element) = &**inner else {
            return Err(arity());
        };
        let element = (**element).clone();
        let items_local = self.one(&items)?;
        let ty = Ty::Array(Box::new(element.clone()));
        let value = if self.flat_words(&element)?.is_some() {
            Value::Runtime(RuntimeFunction::ArrayFlattenWide, vec![items_local])
        } else {
            let objects = self.holds_objects(&element)?;
            Value::Runtime(RuntimeFunction::ArrayFlatten, vec![items_local, objects])
        };
        self.assign("array", ty, value)
    }

    /// An array with the same element in each of a number of places.
    fn repeated(&mut self, item: ExprId, count: ExprId) -> Lowered<Valued> {
        let item = self.expression(item)?;
        let count = self.expression(count)?;
        let count = count.local()?;
        let ty = Ty::Array(Box::new(item.ty.clone()));
        if self.flat_words(&item.ty)?.is_some() {
            let words = item.locals();
            let [first, second] = words.as_slice() else {
                return Err(Problem::Broken("a wide value with other than two words"));
            };
            let value = Value::Runtime(
                RuntimeFunction::ArrayRepeatWide,
                vec![*first, *second, count],
            );
            return self.assign("array", ty, value);
        }
        let objects = self.holds_objects(&item.ty)?;
        let item = item.local()?;
        let value = Value::Runtime(RuntimeFunction::ArrayRepeat, vec![item, count, objects]);
        self.assign("array", ty, value)
    }

    /// The element at a position of an array, which panics if there is none (EXP-42).
    fn element_at(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.expression(*argument)?);
        }
        let array = values.first().ok_or_else(arity)?;
        let element = element_type(&array.ty)?;
        let (array, position) = (array.local()?, values.get(1).ok_or_else(arity)?.local()?);
        let locals: Vec<LocalId> = values
            .iter()
            .map(Valued::local)
            .collect::<Lowered<Vec<_>>>()?;
        let place = match locals.as_slice() {
            [_, _] => None,
            [_, _, place] => Some(*place),
            _ => return Err(arity()),
        };
        self.check_position(&locals, place)?;
        self.array_element_at(array, position, element)
    }

    /// The element at a position of an array, which can be one word or two.
    pub(crate) fn array_element_at(
        &mut self,
        array: LocalId,
        position: LocalId,
        element: Ty,
    ) -> Lowered<Valued> {
        if let Some(key) = self.flat_words(&element)? {
            let first = self.local_of("element", &element)?;
            self.emit(Statement::Let(
                first,
                Value::ElementWide {
                    array,
                    position,
                    words: 2,
                    word: 0,
                },
            ));
            let second = self.local_of("element", &element)?;
            self.emit(Statement::Let(
                second,
                Value::ElementWide {
                    array,
                    position,
                    words: 2,
                    word: 1,
                },
            ));
            return Ok(Valued::flat(first, second, key, element));
        }
        self.assign("element", element, Value::Element(array, position))
    }

    /// Panics unless the array that comes first in `values` has an element at the position that
    /// comes second, with the place in the code for the message (EXP-42).
    pub(crate) fn check_position(
        &mut self,
        values: &[LocalId],
        place: Option<LocalId>,
    ) -> Lowered<()> {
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
            right: length.local()?,
        };
        let inside = self.assign("inside", Ty::Bool, inside)?;
        let (outside, ()) = self.block(|this| {
            let place = match place {
                Some(place) => place,
                None => this.number(Ty::Unit, 0)?.local()?,
            };
            let arguments = vec![position, length.local()?, place];
            let none = Value::Runtime(RuntimeFunction::NoElement, arguments);
            this.assign("none", Ty::Never, none)?;
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: inside.local()?,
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
        let actual = self.assign("length", usize.clone(), Value::Length(value.local()?))?;
        let operator = match length {
            Length::Same => Comparison::Equal,
            Length::SameOrMore => Comparison::GreaterOrEqual,
        };
        let fits = Value::Compare {
            operator,
            compared: Compared::Number(NumberType::Usize),
            left: actual.local()?,
            right: expected.local()?,
        };
        let fits = self.assign("fits", Ty::Bool, fits)?;
        self.leave_unless(fits.local()?, fail);
        for (position, pattern) in (0..).zip(elements) {
            let position = self.number(usize.clone(), position)?;
            let array = value.local()?;
            let position_local = self.one(&position)?;
            let part = self.array_element_at(array, position_local, element.clone())?;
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
pub(crate) fn arity() -> Problem {
    Problem::Broken("a built-in function of arrays with other arguments")
}
