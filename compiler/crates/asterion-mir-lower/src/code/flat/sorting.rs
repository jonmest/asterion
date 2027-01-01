//! Comparing elements of an array and finding their places by an order.

use asterion_abi::{ORDER_ITSELF, RuntimeFunction};
use asterion_core::{Expr, ExprId, Integer, Ty};
use asterion_mir::{LocalId, StaticField, Value};

use crate::code::arrays::{self, Compares};
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};

impl Lowering<'_, '_> {
    /// `array_places(keys, compare, descending)`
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

    /// `array_sort_by(items, compare)`
    pub(crate) fn sorted(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [items, compare] = arguments else {
            return Err(arrays::arity());
        };
        let items = self.expression(*items)?;
        let element = arrays::element_type(&items.ty)?;
        if let Some(key) = self.flat_words(&element)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let compares = self.compares(*compare, &element)?;
        let locals = vec![items.local()?, compares.function, compares.how];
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
                function: order.local()?,
                how: self.number(Ty::Unit, ORDER_ITSELF << 16)?.local()?,
            });
        }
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
