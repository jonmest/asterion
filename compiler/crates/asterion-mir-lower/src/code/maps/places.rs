//! Lowers the changes of arrays, maps, and texts, and what the trees of maps and sets have at a place
//! (TYP-91, decisions 0079 and 0115).
//!
//! The runtime library changes the map itself if nothing else has it, as an array (`arrays.rs`). Finding a key can
//! run code of the program, so it is a function of its own that runs before.

use asterion_abi::{RuntimeFunction, WALK_COUNT, WALK_LEFT};
use asterion_core::{CollectionOperation, ExprId, Integer, Ty};
use asterion_mir::{LocalId, Value};

use crate::code::arrays::{Change, Extra, Reached};
use crate::code::function::{Lowering, Valued};
use crate::code::maps::walks::Part;
use crate::problem::{Lowered, Problem};

impl Lowering<'_, '_> {
    /// A change of an array, a map, or a text, or what a map has at a place.
    pub(crate) fn collection(
        &mut self,
        operation: CollectionOperation,
        arguments: &[ExprId],
    ) -> Lowered<Valued> {
        use CollectionOperation as Operation;
        use Extra::{Nothing, Objects};
        use Reached::{Owned, Shared};
        use RuntimeFunction as Runtime;
        let (runtime, reached, extra) = match operation {
            Operation::ArrayInsert => (Runtime::ArrayInsertOwned, Shared, Objects),
            Operation::ArrayInsertOwned => (Runtime::ArrayInsertOwned, Owned, Objects),
            Operation::ArrayRemove => (Runtime::ArrayRemoveOwned, Shared, Nothing),
            Operation::ArrayRemoveOwned => (Runtime::ArrayRemoveOwned, Owned, Nothing),
            Operation::TextAppend => (Runtime::TextJoin, Shared, Nothing),
            Operation::TextAppendOwned => (Runtime::TextAppendOwned, Owned, Nothing),
            Operation::TextAppendJsonEscaped => (Runtime::TextAppendJsonEscaped, Owned, Nothing),
            Operation::TextAppendI64 => (Runtime::TextAppendI64, Owned, Nothing),
            Operation::TextAppendU64 => (Runtime::TextAppendU64, Owned, Nothing),
            Operation::TextAppendF64 => (Runtime::TextAppendF64, Owned, Nothing),
            Operation::MapPut => return self.changed_map(Runtime::MapPutOwned, Shared, arguments),
            Operation::MapPutOwned => {
                return self.changed_map(Runtime::MapPutOwned, Owned, arguments);
            }
            Operation::MapWithout => {
                return self.changed_map(Runtime::MapWithoutOwned, Shared, arguments);
            }
            Operation::MapWithoutOwned => {
                return self.changed_map(Runtime::MapWithoutOwned, Owned, arguments);
            }
            Operation::ArrayPlaces => return self.places_of(arguments),
            Operation::MapFind => return self.found_key(arguments),
            Operation::MapNew => return self.new_map(arguments),
            Operation::MapCollect => return self.collected(arguments),
            Operation::MapEntries => return self.entries(Runtime::MapEntries, arguments),
            Operation::MapUnsorted => return self.entries(Runtime::MapUnsorted, arguments),
            Operation::MapWalk => return self.walk(arguments),
            Operation::MapWalkCount => return self.walk_number(WALK_COUNT, arguments),
            Operation::MapWalkLeft => return self.walk_number(WALK_LEFT, arguments),
            Operation::MapWalkKey => return self.walk_entry(Part::Key, arguments),
            Operation::MapWalkValue => return self.walk_entry(Part::Value, arguments),
            Operation::MapWalkOn => return self.walk_on(arguments),
            Operation::MapRevalued => return self.revalued(Runtime::MapRevalued, arguments),
            Operation::MapPicked => return self.revalued(Runtime::MapPicked, arguments),
            Operation::MapKey => return self.key_at(arguments),
            Operation::MapLike => return self.map_like(arguments),
            Operation::HashOf => return self.hash_of(arguments),
            Operation::HashBoth => return self.hash_both(arguments),
            Operation::MapNextLeaf => return self.next_leaf(arguments),
            Operation::MapLeaf => return self.leaf(arguments),
            Operation::MapValue => return self.value_at(Runtime::MapValue, arguments),
            Operation::MapHold => return self.changed_map(Runtime::MapHold, Shared, arguments),
            // A debugger can show the map before it has a value there again.
            Operation::MapTake if self.context.naming.is_some() => {
                return self.value_at(Runtime::MapValue, arguments);
            }
            Operation::MapTake => return self.value_at(Runtime::MapTake, arguments),
            Operation::ArraySortByKeys
            | Operation::ArraySortByOwned
            | Operation::ArraySortByKeysOwned => {
                return Err(Problem::Broken("a sort is not a change of a collection"));
            }
        };
        let change = Change {
            runtime,
            reached,
            extra,
        };
        self.changed_array(change, arguments)
    }

    /// `map_find(map, key, compare)`
    fn found_key(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [map, key, compare, order @ ..] = arguments else {
            return Err(arity());
        };
        let (map, key) = (self.expression(*map)?, self.expression(*key)?);
        self.forbid_flat_map(&map.ty)?;
        if self.is_hashed(&map.ty) {
            let order = self.order_of_keys(&key.ty, order)?;
            let kinds = self.kinds(&map.ty)?;
            let locals = vec![map.local()?, key.local()?, order, kinds];
            let place = Value::Runtime(RuntimeFunction::MapFind, locals);
            return self.assign("place", Ty::Integer(Integer::Usize), place);
        }
        let compares = self.compares(*compare, &key.ty)?;
        let locals = vec![map.local()?, key.local()?, compares.function, compares.how];
        let place = Value::Runtime(RuntimeFunction::MapFind, locals);
        self.assign("place", Ty::Integer(Integer::Usize), place)
    }

    /// `map_next_leaf(map, place)`
    fn next_leaf(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let (_, locals) = self.map_and_place(arguments)?;
        let place = Value::Runtime(RuntimeFunction::MapNextLeaf, locals);
        self.assign("place", Ty::Integer(Integer::Usize), place)
    }

    /// `map_leaf(map, place)`
    fn leaf(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let (map, locals) = self.map_and_place(arguments)?;
        let ty = self.context.fields_of(&map, None)?.field("root")?.1;
        let leaf = Value::Runtime(RuntimeFunction::MapLeaf, locals);
        self.assign("leaf", ty, leaf)
    }

    /// `map_value(map, place)` or `map_take(map, place)`
    fn value_at(&mut self, runtime: RuntimeFunction, arguments: &[ExprId]) -> Lowered<Valued> {
        let (map, mut locals) = self.map_and_place(arguments)?;
        let Ty::Named { arguments, .. } = &map else {
            return Err(Problem::Broken("a value of something that is not a map"));
        };
        let ty = arguments.get(1).cloned().ok_or_else(arity)?;
        locals.push(self.holds_objects(&ty)?);
        let value = Value::Runtime(runtime, locals);
        self.assign("value", ty, value)
    }

    /// The type of a map, and the map and a place in it.
    fn map_and_place(&mut self, arguments: &[ExprId]) -> Lowered<(Ty, Vec<LocalId>)> {
        let [map, place] = arguments else {
            return Err(arity());
        };
        let (map, place) = (self.expression(*map)?, self.expression(*place)?);
        let ty = map.ty.clone();
        Ok((ty, vec![map.local()?, place.local()?]))
    }

    /// A map with a change, which is made in place if it is the variable's own and nothing else has the map.
    fn changed_map(
        &mut self,
        runtime: RuntimeFunction,
        reached: Reached,
        arguments: &[ExprId],
    ) -> Lowered<Valued> {
        let (first, rest) = arguments.split_first().ok_or_else(arity)?;
        // The place, the key, and the value. What is after them is the order of the keys.
        let (rest, order) = rest.split_at(rest.len().min(3));
        let (map, others) = self.changed_and_others(reached, *first, rest)?;
        self.forbid_flat_map(&map.ty)?;
        let mut values = vec![map.local()?];
        values.extend(
            others
                .iter()
                .map(Valued::local)
                .collect::<Lowered<Vec<_>>>()?,
        );
        if let [_, key, _] = others.as_slice()
            && self.is_hashed(&map.ty)
        {
            values.push(self.order_of_keys(&key.ty, order)?);
        } else if let [_, key, value] = others.as_slice() {
            let mut bits = Vec::new();
            for ty in [&key.ty, &value.ty] {
                bits.push(self.context.type_bit(ty, &self.scope)?);
            }
            values.push(
                self.assign("kinds", Ty::Unit, Value::Types(bits))?
                    .local()?,
            );
        }
        if reached == Reached::Owned {
            self.empty_place(*first)?;
        }
        self.assign("map", map.ty, Value::Runtime(runtime, values))
    }
}

/// The error for a built-in function with other arguments than it has.
fn arity() -> Problem {
    Problem::Broken("a built-in function of maps with other arguments")
}
