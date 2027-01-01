//! Lowers what only a `Map` or a `Set` has, whose keys are found by their hashes (TYP-91, decision 0115).

use std::iter;

use asterion_abi::{GREATER, Kind, MAP_FIELDS, ORD_COMPARE, ORD_HASH, Order, RuntimeFunction};
use asterion_core::{Expr, ExprId, Integer, Ty};
use asterion_mir::{LocalId, Static, StaticField, StaticId, TypeBit, Value};

use crate::code::function::{Lowering, Valued};
use crate::context::Context;
use crate::problem::{Lowered, Problem};
use crate::statics;

impl Lowering<'_, '_> {
    /// Whether a type is `Map` or `Set`. A `SortedMap` and a `SortedSet` have the other tree.
    pub(crate) fn is_hashed(&self, ty: &Ty) -> bool {
        let known = &self.context.core.known;
        matches!(ty, Ty::Named { id, .. } if [known.map, known.set].contains(&Some(*id)))
    }

    /// Refuses a map whose keys or values take two words, so its type stays an object.
    pub(crate) fn forbid_flat_map(&mut self, map: &Ty) -> Lowered<()> {
        let Ty::Named { arguments, .. } = map else {
            return Ok(());
        };
        for ty in arguments {
            if let Some(key) = self.flat_words(ty)? {
                return Err(Problem::DisabledFlat(Box::new(key)));
            }
        }
        Ok(())
    }

    /// The order of the keys of a map: one that the runtime library can follow, or else the evidence for `Ord`,
    /// which is the last argument of the operation.
    pub(crate) fn order_of_keys(&mut self, key: &Ty, order: &[ExprId]) -> Lowered<LocalId> {
        if let Some(key) = self.flat_words(key)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        if let Some(order) = self.known_order(key)? {
            return Ok(order);
        }
        let body = self.body;
        let [order] = order else {
            return Err(Problem::Broken("a map without the order of its keys"));
        };
        let Expr::Function(used) = &body.expressions[*order] else {
            return Err(Problem::Broken("an order of keys that is no evidence"));
        };
        let [evidence] = &used.evidence[..] else {
            return Err(Problem::Broken("an order of keys without evidence"));
        };
        self.context.check_order_of_keys()?;
        self.evidence(evidence)
    }

    /// The local with the order of a type, if the runtime library can follow it (decision 0129).
    pub(crate) fn known_order(&mut self, ty: &Ty) -> Lowered<Option<LocalId>> {
        let value = match self.context.known_order(ty)? {
            None => return Ok(None),
            Some(StaticField::Number(tag)) => Value::Number(tag),
            Some(StaticField::Static(order)) => Value::Static(order),
            Some(StaticField::Code(_)) => return Err(Problem::Broken("an order that is code")),
        };
        Ok(Some(self.assign("order", Ty::Unit, value)?.local()?))
    }

    /// What the keys and values of a map are, as `ast_map_find` gets it.
    pub(crate) fn kinds(&mut self, map: &Ty) -> Lowered<LocalId> {
        self.forbid_flat_map(map)?;
        let Ty::Named { arguments, .. } = map else {
            return Err(Problem::Broken("a map of another type"));
        };
        let mut bits = Vec::new();
        for ty in arguments {
            bits.push(self.context.type_bit(ty, &self.scope)?);
        }
        // A set has only keys, and a map with `Unit` as values has nothing in them.
        let has_values = arguments.get(1).is_some_and(|values| *values != Ty::Unit);
        bits.resize(2, TypeBit::Number);
        bits.push(if has_values {
            TypeBit::Number
        } else {
            TypeBit::Object
        });
        self.assign("kinds", Ty::Unit, Value::Types(bits))?.local()
    }

    /// `map_new(keys, values)`, which is the same object each time. The two arrays only say the types.
    pub(super) fn new_map(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let mut types = Vec::new();
        for argument in arguments {
            let Expr::Array { ty, .. } = &self.body.expressions[*argument] else {
                return Err(Problem::Broken("a new map without arrays"));
            };
            types.push(ty.clone());
        }
        let map = self.map_of(&types)?;
        self.forbid_flat_map(&map)?;
        let object = self.context.empty_map()?;
        self.assign("map", map, Value::Static(object))
    }

    /// `map_collect(keys, values, compare)`
    pub(super) fn collected(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [keys, values, _, order @ ..] = arguments else {
            return Err(arity());
        };
        let (keys, values) = (self.expression(*keys)?, self.expression(*values)?);
        let map = self.map_of(&[keys.ty.clone(), values.ty.clone()])?;
        let Ty::Named { arguments, .. } = &map else {
            return Err(arity());
        };
        let key = arguments.first().ok_or_else(arity)?;
        let order = self.order_of_keys(key, order)?;
        // The values come in an array in any case, also those that need no room in the map.
        let kinds = self.kinds(&map)?;
        let locals = vec![keys.local()?, values.local()?, order, kinds];
        self.assign(
            "map",
            map,
            Value::Runtime(RuntimeFunction::MapCollect, locals),
        )
    }

    /// The type `Map` with these arrays of keys and of values.
    pub(super) fn map_of(&self, arrays: &[Ty]) -> Lowered<Ty> {
        let id = self.context.core.known.map;
        let id = id.ok_or(Problem::Broken("a map without the type `Map`"))?;
        let mut arguments = Vec::new();
        for array in arrays {
            let Ty::Array(element) = array else {
                return Err(arity());
            };
            arguments.push(Ty::clone(element));
        }
        Ok(Ty::Named {
            id,
            name: "Map".to_owned(),
            arguments: arguments.into(),
        })
    }

    /// `map_like(map, keys, values)`
    pub(super) fn map_like(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [map, keys, values] = arguments else {
            return Err(arity());
        };
        let map = self.expression(*map)?;
        self.forbid_flat_map(&map.ty)?;
        let (keys, values) = (self.expression(*keys)?, self.expression(*values)?);
        let like = self.map_of(&[keys.ty.clone(), values.ty.clone()])?;
        let kinds = self.kinds(&like)?;
        let locals = vec![map.local()?, keys.local()?, values.local()?, kinds];
        self.assign(
            "map",
            like,
            Value::Runtime(RuntimeFunction::MapLike, locals),
        )
    }

    /// `map_key(map, place)`
    pub(super) fn key_at(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [map, place] = arguments else {
            return Err(arity());
        };
        let (map, place) = (self.expression(*map)?, self.expression(*place)?);
        let Ty::Named { arguments, .. } = &map.ty else {
            return Err(arity());
        };
        let key = arguments.first().cloned().ok_or_else(arity)?;
        let value = Value::Runtime(RuntimeFunction::MapKey, vec![map.local()?, place.local()?]);
        self.assign("key", key, value)
    }

    /// `map_entries(map)`, or `map_unsorted(map)`. The declaration of `Map` has their type as that of its root, which only the
    /// runtime library reads.
    pub(super) fn entries(
        &mut self,
        runtime: RuntimeFunction,
        arguments: &[ExprId],
    ) -> Lowered<Valued> {
        let [map] = arguments else {
            return Err(arity());
        };
        let map = self.expression(*map)?;
        self.forbid_flat_map(&map.ty)?;
        let ty = self.context.fields_of(&map.ty, None)?.field("root")?.1;
        // A loop over a map reads its values, also if they are `Unit`. One over a set does not.
        let is_set =
            matches!(&map.ty, Ty::Named { id, .. } if Some(*id) == self.context.core.known.set);
        let kinds = if is_set {
            self.kinds(&map.ty)?
        } else {
            let mut bits = Vec::new();
            if let Ty::Named { arguments, .. } = &map.ty {
                for ty in arguments {
                    bits.push(self.context.type_bit(ty, &self.scope)?);
                }
            }
            self.assign("kinds", Ty::Unit, Value::Types(bits))?
                .local()?
        };
        let locals = vec![map.local()?, kinds];
        self.assign("entries", ty, Value::Runtime(runtime, locals))
    }

    /// `hash_of(value)`
    pub(super) fn hash_of(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [value] = arguments else {
            return Err(arity());
        };
        let value = self.expression(*value)?;
        let runtime = match statics::order_of(&value.ty) {
            Some(Order::Signed | Order::Unsigned) => RuntimeFunction::HashWord,
            Some(Order::Double) => RuntimeFunction::HashDouble,
            Some(Order::Text) => RuntimeFunction::HashText,
            // The library hashes an `f32` as an `f64`.
            Some(Order::Called | Order::Single) | None => {
                return Err(Problem::Broken("the hash of something without one"));
            }
        };
        let hash = Value::Runtime(runtime, vec![value.local()?]);
        self.assign("hash", Ty::Integer(Integer::U64), hash)
    }

    /// `hash_both(first, second)`
    pub(super) fn hash_both(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [first, second] = arguments else {
            return Err(arity());
        };
        let (first, second) = (self.expression(*first)?, self.expression(*second)?);
        let locals = vec![first.local()?, second.local()?];
        let hash = Value::Runtime(RuntimeFunction::HashBoth, locals);
        self.assign("hash", Ty::Integer(Integer::U64), hash)
    }
}

impl Context<'_> {
    /// Makes sure that the runtime library finds the functions for keys in the evidence for `Ord`.
    fn check_order_of_keys(&self) -> Lowered<()> {
        let wrong = Problem::Broken("`Ord` is not as the runtime library knows it");
        let ord = self.core.known.ord;
        let mut all = self.core.implementations.iter();
        // Without one, no map has an entry.
        let Some(own) = all.find(|own| Some(own.of) == ord) else {
            return Ok(());
        };
        let is_at = |name: &str, position: u32| {
            let position = usize::try_from(position).ok();
            let member = position.and_then(|position| own.functions.get(position));
            member.is_some_and(|member| member.name == name)
        };
        let compare = own.functions.first().map(|compare| compare.wanted);
        let result = self.signature(compare.ok_or(wrong)?)?.result.clone();
        let greater = self.fields_of(&result, Some("Greater"))?;
        let is_known = is_at("compare", ORD_COMPARE) && is_at("_hash", ORD_HASH);
        if is_known && u64::from(greater.tag) == GREATER {
            Ok(())
        } else {
            Err(Problem::Broken(
                "`Ord` is not as the runtime library knows it",
            ))
        }
    }

    /// The object that every new map is.
    fn empty_map(&mut self) -> Lowered<StaticId> {
        let nothing = StaticField::Number(0);
        let root = self.add_static(Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields: vec![nothing; 2],
        })?;
        let others = (1..MAP_FIELDS).map(|_| nothing);
        self.add_static(Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields: iter::once(StaticField::Static(root))
                .chain(others)
                .collect(),
        })
    }
}

/// The error for a built-in function with other arguments than it has.
fn arity() -> Problem {
    Problem::Broken("an operation of a map with other arguments")
}
