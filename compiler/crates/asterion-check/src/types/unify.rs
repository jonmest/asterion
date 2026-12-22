//! Finds out which types unknown types stand for, by making pairs of types equal (TYP-15).

use asterion_diag::ErrorReported;
use asterion_resolve::{ParamId, Primitive};
use asterion_span::{Arena, ArenaIndex, NodeId, Symbol, UnorderedMap, UnorderedSet};

use crate::code::effects::generics::FixedInClause;
use crate::types::limits::{TYPE_DEPTH, TYPE_SIZE, TYPE_STEPS};
use crate::types::ty::{Function, Ty, TyId, Types};

/// A type that is still to be found out.
pub type VariableId = ArenaIndex<Variable>;

/// What is known about a type that is still to be found out.
#[derive(Debug, Clone, Copy)]
pub struct Variable {
    kind: VariableKind,
    pub(super) binding: Option<TyId>,
    pub(super) origin: Origin,
    pub(super) node: NodeId,
}

/// Which types a variable can stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VariableKind {
    /// All types.
    Any,
    /// The type of an integer literal: all numbers (LEX-13).
    Integer,
    /// The type of a literal with a fraction: `f32` or `f64`.
    Float,
    /// Effects.
    Row,
}

/// Why a variable exists, for the message if its type cannot be found out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    /// A number.
    Literal,
    /// A parameter of a closure.
    Parameter,
    /// The result of a closure.
    Result,
    /// The elements of a list.
    Element,
    /// A typed hole.
    Hole,
    /// The effects of a function or a closure.
    Effects,
    /// The type parameter `name` of `of`, where `of` is used.
    Generic { name: Symbol, of: Symbol },
    /// A type parameter that names the type of an effect of a function parameter. It is `Never`
    /// if the function that is passed does not have that effect (EFF-09, TYP-41).
    OfEffect { name: Symbol, of: Symbol },
}

/// A variable whose type was never found out.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Unknown {
    pub(crate) id: VariableId,
    pub(crate) origin: Origin,
    pub(crate) node: NodeId,
}

/// How two types relate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Comparison {
    Equal,
    /// They are equal if some types that are not known yet are the right ones.
    Possible,
    Different,
}

/// Why two types cannot be made equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mismatch {
    /// They are different.
    Different,
    /// One would have to contain itself.
    Endless,
    /// They are too large to compare (ARC-20).
    TooLarge,
    /// A row has one effect several times, and there are several ways in which they can be
    /// those of the other row (EFF-03).
    Unclear,
}

/// Types, some of which are still to be found out.
#[derive(Default)]
pub(crate) struct Unifier {
    pub(crate) types: Types,
    pub(super) variables: Arena<Variable>,
    /// Variables before their changes, so that an attempt can be undone.
    history: Vec<(VariableId, Variable)>,
    /// How many times a variable got a type, not counting what was undone.
    pub(crate) bindings: usize,
    steps: usize,
    /// The types that the bounds of the type parameters of operations fix in their clauses, as in
    /// `I: Iter[Item = i32]` (EFF-02).
    pub(crate) fixed: Vec<FixedInClause>,
}

impl Unifier {
    /// Starts with types that have no variables.
    pub(crate) fn with(types: Types) -> Self {
        Self {
            types,
            ..Self::default()
        }
    }

    pub(crate) fn variable(&mut self, kind: VariableKind, origin: Origin, node: NodeId) -> TyId {
        let id = self.variables.alloc(Variable {
            kind,
            binding: None,
            origin,
            node,
        });
        self.types.add(Ty::Variable(id))
    }

    /// How many variables there are.
    pub(crate) fn variable_count(&self) -> usize {
        self.variables.len()
    }

    /// The types of the first `count` variables that have one.
    pub(crate) fn older_than(&self, count: usize) -> Vec<TyId> {
        let variables = self.variables.iter().take(count);
        variables
            .filter_map(|(_, variable)| variable.binding)
            .collect()
    }

    /// The type parameters in a type, also in the types of its variables.
    pub(crate) fn parameters_in(&self, ty: TyId) -> Vec<ParamId> {
        let mut found = Vec::new();
        let mut seen = UnorderedSet::default();
        let mut left = vec![ty];
        while let Some(ty) = left.pop() {
            let ty = self.resolve(ty);
            if !seen.insert(ty) {
                continue;
            }
            if let Ty::Param(parameter) = self.types.get(ty) {
                found.push(*parameter);
            }
            left.extend(self.types.get(ty).parts());
        }
        found
    }

    /// Replaces a variable by what it stands for. The parts of the type can still be variables.
    pub(crate) fn resolve(&self, mut id: TyId) -> TyId {
        while let Ty::Variable(variable) = self.types.get(id)
            && let Some(binding) = self.variables[*variable].binding
        {
            id = binding;
        }
        id
    }

    /// What is known about a type.
    pub(crate) fn get(&self, id: TyId) -> &Ty {
        self.types.get(self.resolve(id))
    }

    pub(crate) fn is(&self, id: TyId, primitive: Primitive) -> bool {
        *self.get(id) == Ty::Primitive(primitive)
    }

    /// The kind of an unknown type, or `None` if the type is known.
    pub(crate) fn kind(&self, id: TyId) -> Option<VariableKind> {
        if let Ty::Variable(variable) = self.get(id) {
            Some(self.variables[*variable].kind)
        } else {
            None
        }
    }

    /// Makes two types equal. If that is impossible, nothing changes.
    pub(crate) fn unify(&mut self, left: TyId, right: TyId) -> Result<(), Mismatch> {
        self.history.clear();
        let result = self.equal(left, right, 0);
        if result.is_err() {
            self.undo(0);
        }
        result
    }

    /// Makes two types equal until [`Unifier::undo`] goes back to the number of changes before.
    /// Changes can remain if it is impossible.
    pub(crate) fn attempt(&mut self, left: TyId, right: TyId) -> Result<(), Mismatch> {
        self.equal(left, right, 0)
    }

    /// The number of changes that can be undone.
    pub(crate) fn changes(&self) -> usize {
        self.history.len()
    }

    /// Undoes all changes after the first `count`.
    pub(crate) fn undo(&mut self, count: usize) {
        while self.history.len() > count
            && let Some((id, before)) = self.history.pop()
        {
            self.variables[id] = before;
            self.bindings -= 1;
        }
    }

    /// Finds out whether two types are equal or can become equal, without changing anything.
    pub(crate) fn compare(&mut self, left: TyId, right: TyId) -> Comparison {
        let count = self.history.len();
        let result = self.equal(left, right, 0);
        let is_changed = self.history.len() > count;
        self.undo(count);
        match result {
            Ok(()) if is_changed => Comparison::Possible,
            Ok(()) => Comparison::Equal,
            Err(_) => Comparison::Different,
        }
    }

    pub(super) fn equal(&mut self, left: TyId, right: TyId, depth: usize) -> Result<(), Mismatch> {
        let (left, right) = (self.resolve(left), self.resolve(right));
        if left == right {
            return Ok(());
        }
        self.step(depth)?;
        if self.is_row(left) || self.is_row(right) {
            return self.equal_rows(left, right, depth);
        }
        let pair = (self.types.get(left).clone(), self.types.get(right).clone());
        match pair {
            (Ty::Variable(variable), Ty::Variable(other)) => {
                let kinds = (self.variables[variable].kind, self.variables[other].kind);
                // One that is `Never` if nothing decides it stays, and otherwise the stricter one.
                let stays = kinds == (VariableKind::Any, VariableKind::Any)
                    && self.variables[variable].origin.is_never_by_default();
                if !stays && matches!(kinds, (VariableKind::Any, _) | (_, VariableKind::Float)) {
                    self.bind(variable, right);
                } else {
                    self.bind(other, left);
                }
                Ok(())
            }
            (Ty::Variable(variable), ty) => self.assign(variable, &ty, right),
            (ty, Ty::Variable(variable)) => self.assign(variable, &ty, left),
            (Ty::Error(_), _) | (_, Ty::Error(_)) => Ok(()),
            (Ty::Named(item, left), Ty::Named(other, right))
            | (Ty::Effect(item, left), Ty::Effect(other, right))
                if item == other =>
            {
                self.all_equal(&left, &right, depth)
            }
            (Ty::Array(left), Ty::Array(right)) => self.equal(left, right, depth + 1),
            (Ty::Tuple(left), Ty::Tuple(right)) => self.all_equal(&left, &right, depth),
            (Ty::Function(left), Ty::Function(right)) => self.equal_functions(&left, &right, depth),
            (
                Ty::Primitive(_)
                | Ty::Array(_)
                | Ty::Param(_)
                | Ty::Associated(_)
                | Ty::Named(..)
                | Ty::Tuple(_)
                | Ty::Function(_)
                | Ty::Row(_)
                | Ty::Effect(..),
                _,
            ) => Err(Mismatch::Different),
        }
    }

    fn equal_functions(
        &mut self,
        left: &Function,
        right: &Function,
        depth: usize,
    ) -> Result<(), Mismatch> {
        if left.local != right.local {
            return Err(Mismatch::Different);
        }
        self.all_equal(&left.parameters, &right.parameters, depth)?;
        self.equal(left.result, right.result, depth + 1)?;
        self.equal(left.row, right.row, depth + 1)
    }

    fn all_equal(&mut self, left: &[TyId], right: &[TyId], depth: usize) -> Result<(), Mismatch> {
        if left.len() != right.len() {
            return Err(Mismatch::Different);
        }
        for (left, right) in left.iter().zip(right) {
            self.equal(*left, *right, depth + 1)?;
        }
        Ok(())
    }

    fn assign(&mut self, variable: VariableId, ty: &Ty, id: TyId) -> Result<(), Mismatch> {
        let fits = match (self.variables[variable].kind, ty) {
            (VariableKind::Any, _) | (_, Ty::Error(_)) => true,
            (VariableKind::Integer, Ty::Primitive(primitive)) => primitive.is_number(),
            (VariableKind::Float, Ty::Primitive(primitive)) => primitive.is_float(),
            (VariableKind::Integer | VariableKind::Float | VariableKind::Row, _) => false,
        };
        if !fits {
            return Err(Mismatch::Different);
        }
        self.assign_any(variable, id)
    }

    /// Lets a variable stand for a type, unless the type contains the variable.
    pub(super) fn assign_any(&mut self, variable: VariableId, ty: TyId) -> Result<(), Mismatch> {
        self.check_not_inside(variable, ty, &mut UnorderedSet::default(), 0)?;
        self.bind(variable, ty);
        Ok(())
    }

    pub(super) fn bind(&mut self, variable: VariableId, to: TyId) {
        self.bindings += 1;
        self.history.push((variable, self.variables[variable]));
        self.variables[variable].binding = Some(to);
    }

    fn check_not_inside(
        &mut self,
        variable: VariableId,
        ty: TyId,
        seen: &mut UnorderedSet<TyId>,
        depth: usize,
    ) -> Result<(), Mismatch> {
        let ty = self.resolve(ty);
        if !seen.insert(ty) {
            return Ok(());
        }
        self.step(depth)?;
        let ty = self.types.get(ty).clone();
        if ty == Ty::Variable(variable) {
            return Err(Mismatch::Endless);
        }
        for part in ty.parts() {
            self.check_not_inside(variable, part, seen, depth + 1)?;
        }
        Ok(())
    }

    pub(crate) fn step(&mut self, depth: usize) -> Result<(), Mismatch> {
        self.steps += 1;
        if self.steps > TYPE_STEPS || depth > TYPE_DEPTH {
            return Err(Mismatch::TooLarge);
        }
        Ok(())
    }

    /// Gives a number its usual type if nothing else has decided it (LEX-13).
    pub(crate) fn use_number_default(&mut self, id: TyId) -> TyId {
        let resolved = self.resolve(id);
        let Ty::Variable(variable) = *self.types.get(resolved) else {
            return resolved;
        };
        let primitive = match self.variables[variable].kind {
            VariableKind::Integer => Primitive::I32,
            VariableKind::Float => Primitive::F64,
            VariableKind::Any | VariableKind::Row => return resolved,
        };
        let default = self.types.primitive(primitive);
        self.bind(variable, default);
        default
    }

    /// Gives numbers their usual types (LEX-13). This comes before the other defaults, because the
    /// type of a number can say what the effects of a function are (TYP-34).
    pub(crate) fn use_number_defaults(&mut self) {
        let unknown: Vec<_> = self.unknown().collect();
        for Unknown { id, .. } in unknown {
            let default = match self.variables[id].kind {
                VariableKind::Integer => self.types.primitive(Primitive::I32),
                VariableKind::Float => self.types.primitive(Primitive::F64),
                VariableKind::Row | VariableKind::Any => continue,
            };
            self.bind(id, default);
        }
    }

    /// Gives numbers their usual types (LEX-13), holes the type `Never`, because code never gets
    /// past them, and functions no more effects than they were found to have. A type that only an
    /// effect that is not there names is `Never` too, because no value of it is made (EFF-09, TYP-41).
    pub(crate) fn use_defaults(&mut self) {
        let unknown: Vec<_> = self.unknown().collect();
        for Unknown { id, origin, .. } in unknown {
            let default = match self.variables[id].kind {
                VariableKind::Integer => self.types.primitive(Primitive::I32),
                VariableKind::Float => self.types.primitive(Primitive::F64),
                VariableKind::Row => self.types.pure(),
                VariableKind::Any if origin.is_never_by_default() => {
                    self.types.primitive(Primitive::Never)
                }
                VariableKind::Any => continue,
            };
            self.bind(id, default);
        }
    }

    /// Forgets variables that were only needed to compare something, so that nobody asks for them.
    pub(crate) fn discard(&mut self, variables: &[TyId]) {
        let unit = self.types.primitive(Primitive::Unit);
        for variable in variables {
            if let Ty::Variable(variable) = *self.get(*variable) {
                // This stays when an attempt around it is undone.
                self.variables[variable].binding = Some(unit);
            }
        }
    }

    /// Why there is a variable, if `ty` is one that does not stand for anything yet.
    pub(crate) fn origin(&self, ty: TyId) -> Option<Origin> {
        match self.get(ty) {
            Ty::Variable(variable) => Some(self.variables[*variable].origin),
            _ => None,
        }
    }

    /// The variables in a type that do not stand for anything yet.
    pub(crate) fn variables_in(&self, ty: TyId) -> Vec<TyId> {
        let mut seen = UnorderedSet::default();
        let mut left = vec![ty];
        let mut found = Vec::new();
        while let Some(ty) = left.pop() {
            let ty = self.resolve(ty);
            if !seen.insert(ty) {
                continue;
            }
            let content = self.types.get(ty);
            if matches!(content, Ty::Variable(_)) {
                found.push(ty);
            }
            left.extend(content.parts());
        }
        found
    }

    /// The mistake in a type, also if it is in what its variables stand for.
    pub(crate) fn error_in(&self, ty: TyId) -> Option<ErrorReported> {
        let mut seen = UnorderedSet::default();
        let mut left = vec![ty];
        while let Some(ty) = left.pop() {
            let ty = self.resolve(ty);
            if let Ty::Error(error) = self.types.get(ty) {
                return Some(*error);
            }
            if seen.insert(ty) {
                left.extend(self.types.get(ty).parts());
            }
        }
        None
    }

    /// All variables that do not stand for anything yet, in the order of the code.
    pub(crate) fn unknown(&self) -> impl Iterator<Item = Unknown> {
        let unbound = self.variables.iter();
        let unbound = unbound.filter(|(_, variable)| variable.binding.is_none());
        unbound.map(|(id, variable)| Unknown {
            id,
            origin: variable.origin,
            node: variable.node,
        })
    }

    /// Makes all variables that are left stand for the error `error`.
    pub(crate) fn give_up(&mut self, error: ErrorReported) {
        let unknown: Vec<_> = self.unknown().map(|unknown| unknown.id).collect();
        let error = self.types.error(error);
        for variable in unknown {
            self.bind(variable, error);
        }
    }

    /// Copies a type to `target` and replaces all variables inside of it.
    pub(crate) fn finish(
        &self,
        ty: TyId,
        target: &mut Types,
        done: &mut UnorderedMap<TyId, TyId>,
        depth: usize,
    ) -> Result<TyId, Mismatch> {
        let ty = self.resolve(ty);
        if let Some(finished) = done.get(&ty) {
            return Ok(*finished);
        }
        if depth > TYPE_DEPTH {
            return Err(Mismatch::TooLarge);
        }
        if let Ty::Row(_) = self.types.get(ty) {
            let finished = self.finish_row(ty, target, done, depth)?;
            done.insert(ty, finished);
            return Ok(finished);
        }
        let content = self.types.get(ty);
        let content = content.with_parts(|part| self.finish(part, target, done, depth + 1))?;
        let finished = target.add(content);
        if target.size(finished) > TYPE_SIZE {
            return Err(Mismatch::TooLarge);
        }
        done.insert(ty, finished);
        Ok(finished)
    }
}
