//! The names of types and effects in keys. Two modules can each have an effect `Log`, and the keys of their handlers
//! have to differ, also where such a name is inside of another one, as in `State[Item]`. So the first one in the
//! order of the program keeps its name, and each other one gets a number behind it, which no name in Asterion has.

use asterion_core::{Program, Ty};
use asterion_span::{ItemId, UnorderedMap};

/// The names of those that share theirs with an earlier one.
#[derive(Debug, Default)]
pub(crate) struct KeyNames(UnorderedMap<ItemId, String>);

impl KeyNames {
    pub(crate) fn new(core: &Program) -> Self {
        let mut names = Self::default();
        let mut count: UnorderedMap<&str, usize> = UnorderedMap::default();
        let types = core.declared.types.iter();
        let types = types.map(|declared| (declared.id, declared.name.as_str()));
        let effects = core.declared.effects.iter();
        let effects = effects.map(|declared| (declared.id, declared.name.as_str()));
        for (id, name) in types.chain(effects) {
            let before = count.get(name).copied().unwrap_or(0);
            count.insert(name, before + 1);
            if before > 0 {
                names.0.insert(id, format!("{name}#{before}"));
            }
        }
        names
    }

    /// The name of a type or an effect in keys.
    pub(super) fn of<'name>(&'name self, id: ItemId, name: &'name str) -> &'name str {
        self.0.get(&id).map_or(name, String::as_str)
    }

    /// The text of a type in keys.
    pub(crate) fn text(&self, ty: &Ty) -> String {
        self.renamed(ty).to_string()
    }

    fn renamed(&self, ty: &Ty) -> Ty {
        let all = |parts: &[Ty]| parts.iter().map(|part| self.renamed(part)).collect();
        match ty {
            Ty::Named {
                id,
                name,
                arguments,
            } => Ty::Named {
                id: *id,
                name: self.of(*id, name).to_owned(),
                arguments: all(arguments),
            },
            Ty::Effect {
                id,
                name,
                arguments,
            } => Ty::Effect {
                id: *id,
                name: self.of(*id, name).to_owned(),
                arguments: all(arguments),
            },
            Ty::Array(element) => Ty::Array(Box::new(self.renamed(element))),
            Ty::Tuple(parts) => Ty::Tuple(all(parts)),
            Ty::Row(effects) => Ty::Row(all(effects)),
            Ty::Function {
                parameters,
                result,
                effects,
            } => Ty::Function {
                parameters: all(parameters),
                result: Box::new(self.renamed(result)),
                effects: Box::new(self.renamed(effects)),
            },
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never
            | Ty::Parameter(_)
            | Ty::Associated(_) => ty.clone(),
        }
    }
}
