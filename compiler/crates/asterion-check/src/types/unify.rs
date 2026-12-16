//! Finds out which types unknown types stand for, by making pairs of types equal (TYP-15).

use asterion_diag::ErrorReported;
use asterion_resolve::Primitive;
use asterion_span::{Arena, ArenaIndex, NodeId, Symbol, UnorderedMap, UnorderedSet};

use crate::limits::{TYPE_DEPTH, TYPE_STEPS};
use crate::types::ty::{Ty, TyId, Types};

/// A type that is still to be found out.
pub type VariableId = ArenaIndex<Variable>;

/// What is known about a type that is still to be found out.
#[derive(Debug, Clone, Copy)]
pub struct Variable {
    kind: VariableKind,
    binding: Option<TyId>,
    origin: Origin,
    node: NodeId,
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
    /// The type parameter `name` of `of`, where `of` is used.
    Generic { name: Symbol, of: Symbol },
}

/// A variable whose type was never found out.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Unknown {
    pub(crate) id: VariableId,
    pub(crate) origin: Origin,
    pub(crate) node: NodeId,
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
}

/// Types, some of which are still to be found out.
pub(crate) struct Unifier {
    pub(crate) types: Types,
    variables: Arena<Variable>,
    /// Variables before their changes, so that an attempt can be undone.
    history: Vec<(VariableId, Variable)>,
    steps: usize,
}

impl Unifier {
    pub(crate) fn new() -> Self {
        Self {
            types: Types::default(),
            variables: Arena::default(),
            history: Vec::new(),
            steps: 0,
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
            while let Some((id, before)) = self.history.pop() {
                self.variables[id] = before;
            }
        }
        result
    }

    fn equal(&mut self, left: TyId, right: TyId, depth: usize) -> Result<(), Mismatch> {
        let (left, right) = (self.resolve(left), self.resolve(right));
        if left == right {
            return Ok(());
        }
        self.step(depth)?;
        let pair = (self.types.get(left).clone(), self.types.get(right).clone());
        match pair {
            (Ty::Variable(variable), Ty::Variable(other)) => {
                let kinds = (self.variables[variable].kind, self.variables[other].kind);
                // The stricter one stays.
                if matches!(kinds, (VariableKind::Any, _) | (_, VariableKind::Float)) {
                    self.bind(variable, right);
                } else {
                    self.bind(other, left);
                }
                Ok(())
            }
            (Ty::Variable(variable), ty) => self.assign(variable, &ty, right),
            (ty, Ty::Variable(variable)) => self.assign(variable, &ty, left),
            (Ty::Error(_), _) | (_, Ty::Error(_)) => Ok(()),
            (Ty::Named(item, left), Ty::Named(other, right)) if item == other => {
                self.all_equal(&left, &right, depth)
            }
            (Ty::Tuple(left), Ty::Tuple(right)) => self.all_equal(&left, &right, depth),
            (Ty::Function(left, left_result), Ty::Function(right, right_result)) => {
                self.all_equal(&left, &right, depth)?;
                self.equal(left_result, right_result, depth + 1)
            }
            (
                Ty::Primitive(_) | Ty::Param(_) | Ty::Named(..) | Ty::Tuple(_) | Ty::Function(..),
                _,
            ) => Err(Mismatch::Different),
        }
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
            (VariableKind::Integer | VariableKind::Float, _) => false,
        };
        if !fits {
            return Err(Mismatch::Different);
        }
        self.check_not_inside(variable, id, &mut UnorderedSet::default(), 0)?;
        self.bind(variable, id);
        Ok(())
    }

    fn bind(&mut self, variable: VariableId, to: TyId) {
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

    fn step(&mut self, depth: usize) -> Result<(), Mismatch> {
        self.steps += 1;
        if self.steps > TYPE_STEPS || depth > TYPE_DEPTH {
            return Err(Mismatch::TooLarge);
        }
        Ok(())
    }

    /// Gives numbers their usual types (LEX-13), and holes the type `Never`, because code never
    /// gets past them.
    pub(crate) fn use_defaults(&mut self) {
        let unknown: Vec<_> = self.unknown().collect();
        for Unknown { id, origin, .. } in unknown {
            let default = match self.variables[id].kind {
                VariableKind::Integer => Primitive::I32,
                VariableKind::Float => Primitive::F64,
                VariableKind::Any if origin == Origin::Hole => Primitive::Never,
                VariableKind::Any => continue,
            };
            let default = self.types.primitive(default);
            self.bind(id, default);
        }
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
        let content = self.types.get(ty);
        let content = content.with_parts(|part| self.finish(part, target, done, depth + 1))?;
        let finished = target.add(content);
        done.insert(ty, finished);
        Ok(finished)
    }
}
