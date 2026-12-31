//! Types that no code decides: what they are then, and those that nobody has to know.

use asterion_resolve::Primitive;

use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, Unifier, Unknown, VariableId, VariableKind};

impl Unifier {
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

    /// Gives numbers their usual types (LEX-13), what only code that never ends gives the type `Never`, because code never gets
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
        let Ty::Variable(variable) = self.get(ty) else {
            return None;
        };
        Some(self.variables[*variable].origin)
    }

    /// Forgets the variables after the first `count` that do not stand for anything.
    pub(crate) fn discard_from(&mut self, count: usize) {
        let new = self.variables.iter().skip(count);
        let new = new.filter(|(_, variable)| variable.binding.is_none());
        let new: Vec<VariableId> = new.map(|(id, _)| id).collect();
        let new: Vec<TyId> = new
            .into_iter()
            .map(|id| self.types.add(Ty::Variable(id)))
            .collect();
        self.discard(&new);
    }
}
