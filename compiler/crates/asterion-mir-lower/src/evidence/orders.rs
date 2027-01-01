//! How the runtime library compares the values of a type itself, without calling code of the program (decision 0129).
//!
//! A map looks for a key by its hash and by `==`, and a sort asks for the order of two elements again and again. If
//! nobody wrote the order of a type by hand, all of it follows from the type: which fields there are, and which of
//! them are numbers and texts. So the program has a static object that says this, and the runtime library follows it.

use asterion_abi::{
    ORDER_OF_ARRAY, ORDER_OF_FLAT, ORDER_OF_FLAT2, ORDER_OF_PARTS, ORDER_OF_VARIANTS,
};
use asterion_core::{Definition, FieldType, Implementation, Member, Ty};
use asterion_mir::{Static, StaticField};
use asterion_span::ItemId;

use crate::context::Context;
use crate::evidence::found;
use crate::problem::Lowered;
use crate::statics;
use crate::types::TypeScope;

/// The function of `Ord` that only the compiler and the library write. Where it is that of the trait, somebody
/// wrote the order by hand.
const HASH: &str = "_hash";

/// The function of `Ord` that gives the order of two values.
const COMPARE: &str = "compare";

/// What the hash of a tuple starts with: nothing, so that its first part does.
const NO_START: u64 = 0;

/// The numbers that a flat type's hash starts with and the types of its parts.
struct FlatParts {
    /// The number that the hash starts with.
    start: u64,
    /// The types of the parts.
    parts: Vec<Ty>,
}

impl Context<'_> {
    /// The order of the values of a type as the runtime library gets it: the tag of an `Order`, or an object that
    /// describes it. `None` if only code of the program can compare them: if a part has an order that is written by
    /// hand, or if the type contains itself, because a long list would then need as many calls inside each other.
    pub(crate) fn known_order(&mut self, ty: &Ty) -> Lowered<Option<StaticField>> {
        self.order_inside(ty, &mut Vec::new())
    }

    /// The order in evidence for a type, if it is evidence for `Ord` and the runtime library can follow the order.
    pub(super) fn order_of_evidence(
        &mut self,
        own: &Implementation,
        types: &[Ty],
    ) -> Lowered<Option<StaticField>> {
        if Some(own.of) != self.core.known.ord {
            return Ok(None);
        }
        let ty = self.declared(&own.target, &own.type_parameters, types)?;
        self.known_order(&ty)
    }

    /// The same for a part of the types in `around`.
    fn order_inside(&mut self, ty: &Ty, around: &mut Vec<Ty>) -> Lowered<Option<StaticField>> {
        if let Some(order) = statics::order_of(ty) {
            return Ok(Some(StaticField::Number(u64::from(order.tag()))));
        }
        if let Some(known) = self.known_orders.get(ty) {
            return Ok(*known);
        }
        // Arrays and tuples never have an implementation of their own that somebody writes, and the
        // implementations in the standard library are what `deriving` would write. Their order is
        // known even when no function of the program calls it, so its implementation was removed.
        let derived = matches!(ty, Ty::Array(_) | Ty::Tuple(_)) || self.is_order_derived(ty);
        if statics::has_parameter(ty) || around.contains(ty) || !derived {
            return Ok(None);
        }
        if self
            .immediate_option(ty, &TypeScope::default(), &mut Vec::new())?
            .is_some()
        {
            return Ok(None);
        }
        around.push(ty.clone());
        let order = self.described(ty, around)?;
        around.pop();
        self.known_orders.insert(ty.clone(), order);
        Ok(order)
    }

    /// Whether nobody wrote the order of a type by hand. It says nothing about the types inside.
    fn is_order_derived(&self, ty: &Ty) -> bool {
        // One that somebody wrote has the hash of the trait, which says that there is none.
        let hash = self.member_of_order(ty, HASH);
        hash.is_some_and(|member| member.used.function != member.wanted)
    }

    /// Whether a function is `compare` of `Ord` for a type.
    pub(crate) fn is_compare_of(&self, ty: &Ty, function: ItemId) -> bool {
        let compare = self.member_of_order(ty, COMPARE);
        compare.is_some_and(|member| [member.wanted, member.used.function].contains(&function))
    }

    /// A function of the implementation of `Ord` for a type.
    fn member_of_order(&self, ty: &Ty, name: &str) -> Option<&Member> {
        let ord = self.core.known.ord;
        let mut all = self.core.implementations.iter();
        let own = all.find(|own| Some(own.of) == ord && found::is_for(own, ty))?;
        own.functions.iter().find(|member| member.name == name)
    }

    /// The flat type as the number that its hash starts with and its parts.
    fn flat_parts(&mut self, ty: &Ty) -> Lowered<Option<FlatParts>> {
        match ty {
            Ty::Tuple(parts) => Ok(Some(FlatParts {
                start: NO_START,
                parts: parts.to_vec(),
            })),
            Ty::Named { id, arguments, .. } => {
                let declaration = self.declaration(*id)?;
                let names = &declaration.type_parameters;
                let Definition::Record(fields) = &declaration.definition else {
                    return Ok(None);
                };
                let parts = self.types_of(fields, names, arguments)?;
                Ok(Some(FlatParts { start: 1, parts }))
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Parameter(_)
            | Ty::Associated(_)
            | Ty::Array(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(None),
        }
    }

    /// The order of a type with parts.
    fn described(&mut self, ty: &Ty, around: &mut Vec<Ty>) -> Lowered<Option<StaticField>> {
        if self.flat_layout(ty, &TypeScope::default())?.is_some()
            && let Some(flat) = self.flat_parts(ty)?
        {
            return self.flat_order2(flat.start, &flat.parts, around);
        }
        match ty {
            Ty::Tuple(parts) => self.order_of_parts(NO_START, parts, around),
            Ty::Array(element) => {
                let Some(element) = self.order_inside(element, around)? else {
                    return Ok(None);
                };
                self.order_object(ORDER_OF_ARRAY, vec![element])
            }
            Ty::Named { id, arguments, .. } => {
                let declaration = self.declaration(*id)?;
                let names = &declaration.type_parameters;
                match &declaration.definition {
                    Definition::Record(fields) => {
                        let parts = self.types_of(fields, names, arguments)?;
                        if self.is_flat(ty, &TypeScope::default())? {
                            return self.flat_order(&parts, around);
                        }
                        self.order_of_parts(1, &parts, around)
                    }
                    Definition::Sum(variants) => {
                        let types = variants.iter();
                        let types = types.map(|own| self.types_of(&own.fields, names, arguments));
                        let types = types.collect::<Lowered<Vec<_>>>()?;
                        self.order_of_variants(&types, around)
                    }
                    Definition::Wrapper(inner) => {
                        let inner = self.declared(inner, names, arguments)?;
                        self.order_inside(&inner, around)
                    }
                }
            }
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Parameter(_)
            | Ty::Associated(_)
            | Ty::Function { .. }
            | Ty::Row(_)
            | Ty::Effect { .. } => Ok(None),
        }
    }

    /// The types of the fields of a declaration, with what its type parameters stand for.
    fn types_of(
        &self,
        fields: &[FieldType],
        names: &[String],
        arguments: &[Ty],
    ) -> Lowered<Vec<Ty>> {
        let types = fields.iter();
        let types = types.map(|field| self.declared(&field.ty, names, arguments));
        types.collect()
    }

    /// The order of a record, a tuple, or a variant, whose hash starts with `start`, as that of `deriving`.
    fn order_of_parts(
        &mut self,
        start: u64,
        parts: &[Ty],
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<StaticField>> {
        let mut fields = vec![StaticField::Number(start)];
        for part in parts {
            let Some(order) = self.order_inside(part, around)? else {
                return Ok(None);
            };
            fields.push(order);
        }
        self.order_object(ORDER_OF_PARTS, fields)
    }

    /// The order of a flat record or tuple of two words, whose two words are compared as its parts.
    fn flat_order2(
        &mut self,
        start: u64,
        parts: &[Ty],
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<StaticField>> {
        let [first, second] = parts else {
            return Ok(None);
        };
        let Some(one) = self.order_inside(first, around)? else {
            return Ok(None);
        };
        let Some(two) = self.order_inside(second, around)? else {
            return Ok(None);
        };
        self.order_object(ORDER_OF_FLAT2, vec![StaticField::Number(start), one, two])
    }

    /// The order of a flat record, whose single word is compared as its part.
    fn flat_order(&mut self, parts: &[Ty], around: &mut Vec<Ty>) -> Lowered<Option<StaticField>> {
        let [part] = parts else {
            return Ok(None);
        };
        let Some(order) = self.order_inside(part, around)? else {
            return Ok(None);
        };
        self.order_object(ORDER_OF_FLAT, vec![StaticField::Number(1), order])
    }

    /// The order of a type with variants that have these parts. The hash of each starts with another number.
    fn order_of_variants(
        &mut self,
        variants: &[Vec<Ty>],
        around: &mut Vec<Ty>,
    ) -> Lowered<Option<StaticField>> {
        let mut orders = Vec::new();
        for (start, parts) in (1..).zip(variants) {
            let Some(order) = self.order_of_parts(start, parts, around)? else {
                return Ok(None);
            };
            orders.push(order);
        }
        self.order_object(ORDER_OF_VARIANTS, orders)
    }

    fn order_object(&mut self, tag: u16, fields: Vec<StaticField>) -> Lowered<Option<StaticField>> {
        let object = self.add_static(Static::Object {
            kind: asterion_abi::Kind::Fields,
            tag,
            fields,
        })?;
        Ok(Some(StaticField::Static(object)))
    }
}
