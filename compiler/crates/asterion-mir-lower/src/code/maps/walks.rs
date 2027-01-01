//! Lowers the loops over a `Map` or a `Set` (`Program::with_loops_over_leaves`), and what else goes through one.
//!
//! What a loop has at the moment is an object of the runtime library, which has a reference to the map. Its keys
//! and values are read as the elements of an array are, so they are borrowed from it, and nobody counts
//! references to them unless the body of the loop keeps one.

use asterion_abi::RuntimeFunction;
use asterion_core::{ExprId, Integer, Ty};
use asterion_mir::{LocalId, Operator, Value};

use crate::code::arrays::Reached;
use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::types;

/// What of an entry is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Key,
    Value,
}

impl Lowering<'_, '_> {
    /// `map_walk(map)`, whose type is that of the map.
    pub(super) fn walk(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [map] = arguments else {
            return Err(arity());
        };
        let map = self.expression(*map)?;
        self.forbid_flat_map(&map.ty)?;
        let walk = Value::Runtime(RuntimeFunction::MapWalk, vec![map.local()?]);
        self.assign("walk", map.ty, walk)
    }

    /// `map_walk_on(walk)`, which changes the object of the variable.
    pub(super) fn walk_on(&mut self, arguments: &[ExprId]) -> Lowered<Valued> {
        let [walk] = arguments else {
            return Err(arity());
        };
        let (walk, _) = self.changed_and_others(Reached::Owned, *walk, &[])?;
        let next = Value::Runtime(RuntimeFunction::MapWalkOn, vec![walk.local()?]);
        self.assign("walk", walk.ty, next)
    }

    /// `map_walk_count(walk)`, or `map_walk_left(walk)`
    pub(super) fn walk_number(&mut self, field: u32, arguments: &[ExprId]) -> Lowered<Valued> {
        let [walk] = arguments else {
            return Err(arity());
        };
        let walk = self.expression(*walk)?;
        let number = Value::Field(walk.local()?, field);
        self.assign("count", Ty::Integer(Integer::Usize), number)
    }

    /// `map_walk_key(walk, position)`, or `map_walk_value(walk, position)`
    pub(super) fn walk_entry(&mut self, part: Part, arguments: &[ExprId]) -> Lowered<Valued> {
        let [walk, position] = arguments else {
            return Err(arity());
        };
        let (walk, position) = (self.expression(*walk)?, self.expression(*position)?);
        let Ty::Named { arguments, .. } = &walk.ty else {
            return Err(arity());
        };
        let twice = self.calculated(Operator::Add, position.local()?, position.local()?)?;
        let (place, ty) = match part {
            Part::Key => (twice, arguments.first().cloned()),
            Part::Value => {
                let one = self.number(Ty::Integer(Integer::Usize), 1)?;
                let next = self.calculated(Operator::Add, twice, one.local()?)?;
                (next, arguments.get(1).cloned())
            }
        };
        self.assign(
            "entry",
            ty.unwrap_or(Ty::Unit),
            Value::Element(walk.local()?, place),
        )
    }

    fn calculated(
        &mut self,
        operator: Operator,
        left: LocalId,
        right: LocalId,
    ) -> Lowered<LocalId> {
        let number = Value::Wrapping {
            operator,
            number: types::integer_type(Integer::Usize),
            left,
            right,
        };
        let field = self.assign("field", Ty::Integer(Integer::Usize), number)?;
        field.local()
    }

    /// `map_revalued(map, values)`, or `map_picked(map, from)`
    pub(super) fn revalued(
        &mut self,
        runtime: RuntimeFunction,
        arguments: &[ExprId],
    ) -> Lowered<Valued> {
        let [map, values] = arguments else {
            return Err(arity());
        };
        let (map, values) = (self.expression(*map)?, self.expression(*values)?);
        self.forbid_flat_map(&map.ty)?;
        let (Ty::Named { arguments, .. }, Ty::Array(_)) = (&map.ty, &values.ty) else {
            return Err(arity());
        };
        let key = arguments.first().cloned().ok_or_else(arity)?;
        let new = self.map_of(&[Ty::Array(Box::new(key)), values.ty.clone()])?;
        let kinds = self.kinds(&new)?;
        let (map_local, values_local) = (map.local()?, values.local()?);
        let locals = vec![map_local, values_local, kinds];
        self.assign("map", new, Value::Runtime(runtime, locals))
    }
}

/// The error for a built-in function with other arguments than it has.
fn arity() -> Problem {
    Problem::Broken("a loop over a map with other arguments")
}
