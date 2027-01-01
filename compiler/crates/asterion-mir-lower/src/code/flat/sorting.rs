//! Comparing elements of an array and finding their places by an order.

use asterion_abi::{ORDER_ITSELF, RuntimeFunction};
use asterion_core::{Expr, ExprId, Integer, Ty};
use asterion_mir::{LocalId, StaticField, Value};

use crate::code::arrays::{self, Compares};
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};

impl Lowering<'_, '_> {
    /// `array_places(keys, order, descending)`
    pub(crate) fn places_of(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [keys, compare, descending] = arguments else {
            return Err(arrays::arity());
        };
        let keys = self.expression(*keys)?;
        let element = arrays::element_type(&keys.ty)?;
        if let Some(key) = self.flat_words(&element)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let compares = self.compares(*compare, &element)?;
        let descending = self.expression(*descending)?;
        let locals = vec![
            keys.local()?,
            compares.function,
            descending.local()?,
            compares.how,
        ];
        let ty = Ty::Array(Box::new(Ty::Integer(Integer::Usize)));
        self.assign(
            "places",
            ty,
            Value::Runtime(RuntimeFunction::ArrayPlaces, locals),
        )
    }

    /// `array_sort_by(items, order, descending)`
    pub(crate) fn sorted(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [items, compare, descending] = arguments else {
            return Err(arrays::arity());
        };
        let items = self.expression(*items)?;
        let element = arrays::element_type(&items.ty)?;
        if let Some(key) = self.flat_words(&element)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let compares = self.compares(*compare, &element)?;
        let descending = self.expression(*descending)?;
        let locals = vec![
            items.local()?,
            compares.function,
            descending.local()?,
            compares.how,
        ];
        self.assign(
            "sorted",
            items.ty,
            Value::Runtime(RuntimeFunction::ArraySortBy, locals),
        )
    }

    /// `array_sort_by_owned(items, order, descending)`
    pub(crate) fn sorted_owned(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [items, compare, descending] = arguments else {
            return Err(arrays::arity());
        };
        let Some(items_ty) = self.expression_type(*items)? else {
            return self.sorted(arguments);
        };
        let element = arrays::element_type(&items_ty)?;
        if let Some(key) = self.flat_words(&element)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let Some(compares) = self.known_compares(*compare, &element)? else {
            return self.sorted(arguments);
        };
        let items_id = *items;
        let early = if self.is_variable(items_id)? {
            None
        } else {
            Some(self.expression(items_id)?)
        };
        let descending = self.expression(*descending)?;
        let items = match early {
            Some(value) => value,
            None => self.owned_variable(items_id)?,
        };
        self.empty_place(items_id)?;
        let locals = vec![
            items.local()?,
            compares.function,
            descending.local()?,
            compares.how,
        ];
        self.assign(
            "sorted",
            items.ty,
            Value::Runtime(RuntimeFunction::ArraySortByOwned, locals),
        )
    }

    /// `array_sort_by_keys(items, keys, order, descending)`
    pub(crate) fn sorted_by_keys(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [items, keys, compare, descending] = arguments else {
            return Err(arrays::arity());
        };
        let items = self.expression(*items)?;
        let keys = self.expression(*keys)?;
        let item_element = arrays::element_type(&items.ty)?;
        if let Some(key) = self.flat_words(&item_element)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let key_element = arrays::element_type(&keys.ty)?;
        if let Some(key) = self.flat_words(&key_element)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let compares = self.compares(*compare, &key_element)?;
        let descending = self.expression(*descending)?;
        let locals = vec![
            items.local()?,
            keys.local()?,
            compares.function,
            descending.local()?,
            compares.how,
        ];
        self.assign(
            "sorted",
            items.ty,
            Value::Runtime(RuntimeFunction::ArraySortByKeys, locals),
        )
    }

    /// `array_sort_by_keys_owned(items, keys, order, descending)`
    pub(crate) fn sorted_by_keys_owned(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [items, keys, compare, descending] = arguments else {
            return Err(arrays::arity());
        };
        let Some(compares) = self.keys_order(*items, *keys, *compare)? else {
            return self.sorted_by_keys(arguments);
        };
        let items_id = *items;
        let early = if self.is_variable(items_id)? {
            None
        } else {
            Some(self.expression(items_id)?)
        };
        let keys = self.expression(*keys)?;
        let descending = self.expression(*descending)?;
        let items = match early {
            Some(value) => value,
            None => self.owned_variable(items_id)?,
        };
        self.empty_place(items_id)?;
        let locals = vec![
            items.local()?,
            keys.local()?,
            compares.function,
            descending.local()?,
            compares.how,
        ];
        self.assign(
            "sorted",
            items.ty,
            Value::Runtime(RuntimeFunction::ArraySortByKeysOwned, locals),
        )
    }

    /// The order of the keys of two arrays that are about to sort, if the runtime library follows
    /// it itself. No code is lowered when it does not.
    fn keys_order(
        &mut self,
        items: ExprId,
        keys: ExprId,
        compare: ExprId,
    ) -> Lowered<Option<Compares>> {
        let Some(items_ty) = self.expression_type(items)? else {
            return Ok(None);
        };
        self.checked_element(&items_ty)?;
        let Some(keys_ty) = self.expression_type(keys)? else {
            return Ok(None);
        };
        let key_element = self.checked_element(&keys_ty)?;
        self.known_compares(compare, &key_element)
    }

    /// The element type of an array, if it is not a flat value of two words.
    fn checked_element(&self, array: &Ty) -> Lowered<Ty> {
        let element = arrays::element_type(array)?;
        if let Some(key) = self.flat_words(&element)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        Ok(element)
    }

    /// The type of a variable, a field of one, or the result of a call, without lowering it.
    fn expression_type(&mut self, id: ExprId) -> Lowered<Option<Ty>> {
        if let Expr::Variable(variable) = &self.body.expressions[id] {
            return Ok(Some(self.body.variables[*variable].ty.clone()));
        }
        if let Expr::Field { value, name } = &self.body.expressions[id] {
            let (value, name) = (*value, name.clone());
            let Some(ty) = self.expression_type(value)? else {
                return Ok(None);
            };
            let (_, _, found) = self.context.field_words(&ty, None, &name, &self.scope)?;
            return Ok(Some(found));
        }
        if let Expr::Call { used, .. } = &self.body.expressions[id] {
            return Ok(Some(self.result_type(used)?));
        }
        Ok(None)
    }

    /// An order that the runtime library follows itself, without code of the program, if `compare` is
    /// one. No code is lowered when it is not.
    fn known_compares(&mut self, compare: ExprId, of: &Ty) -> Lowered<Option<Compares>> {
        let function = if let Expr::Function(used) = &self.body.expressions[compare] {
            Some(used.function)
        } else {
            None
        };
        let is_compare = function.is_some_and(|function| self.context.is_compare_of(of, function));
        if !is_compare {
            return Ok(None);
        }
        let Some(order) = self.context.known_order(of)? else {
            return Ok(None);
        };
        let value = match order {
            StaticField::Static(order) => Value::Static(order),
            StaticField::Number(tag) => Value::Number(tag),
            StaticField::Code(_) => return Err(Problem::Broken("an order that is code")),
        };
        let function = self.assign("order", Ty::Unit, value)?.local()?;
        let how = self.number(Ty::Unit, ORDER_ITSELF << 16)?.local()?;
        Ok(Some(Compares { function, how }))
    }

    /// The function that compares two values, for a function of the runtime library. `compare` of `Ord`
    /// for a type parameter would be a new closure around the evidence, so the runtime library gets the
    /// evidence itself, and can see whether it is that of numbers or texts (decision 0079). For a type whose order
    /// it can follow, it gets that order (decision 0129). `of` is the type of the values.
    pub(crate) fn compares(&mut self, compare: ExprId, of: &Ty) -> Lowered<Compares> {
        if let Some(known) = self.known_compares(compare, of)? {
            return Ok(known);
        }
        let body = self.body;
        if let Expr::Function(used) = &body.expressions[compare]
            && used.member.is_some()
            && let [evidence] = self.member_hidden(used)?[..]
        {
            let (_, position) = self.context.member(used.function)?;
            let position = u64::try_from(position).map_err(|_| arrays::arity())?;
            let greater = self.greater(&self.result_type(used)?)?;
            let how = greater | position.saturating_add(1) << 16;
            return Ok(Compares {
                function: evidence,
                how: self.number(Ty::Unit, how)?.local()?,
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
            function: function.local()?,
            how: self.number(Ty::Unit, greater)?.local()?,
        })
    }

    /// The position of the variant `Greater` of `Ordering`.
    fn greater(&self, ordering: &Ty) -> Lowered<u64> {
        let greater = self.context.fields_of(ordering, Some("Greater"))?;
        Ok(u64::from(greater.tag))
    }
    /// 1 if values of a type are objects, otherwise 0.
    pub(crate) fn holds_objects(&mut self, ty: &Ty) -> Lowered<LocalId> {
        let bit = self.context.type_bit(ty, &self.scope)?;
        self.assign("objects", Ty::Unit, Value::Types(vec![bit]))?
            .local()
    }
}
