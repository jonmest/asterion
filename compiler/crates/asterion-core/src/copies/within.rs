//! What the type parameters and the evidence of some code stand for in another place.

use asterion_span::{ItemId, UnorderedMap};

use crate::traits::{Evidence, Implementation, Need, Used};
use crate::ty::{Associated, Ty};

/// The implementations of a program.
pub(super) type Implementations<'program> = UnorderedMap<ItemId, &'program Implementation>;

/// The type parameters and the needs of the place that the code comes to.
#[derive(Clone, Copy)]
pub(super) struct Outside<'program> {
    pub(super) names: &'program [String],
    pub(super) needs: &'program [Need],
}

/// The code of a declaration, as it is in another place.
#[derive(Clone, Copy)]
pub(super) struct Within<'program> {
    pub(super) all: &'program Implementations<'program>,
    /// The type parameters of the code, or some of them, with what they stand for.
    pub(super) names: &'program [String],
    pub(super) types: &'program [Ty],
    /// The needs of the code, with the evidence for them.
    pub(super) needs: &'program [Need],
    pub(super) evidence: &'program [Evidence],
    /// How many more needs the other place has, for evidence that comes after these, as that of
    /// the clauses of handlers.
    pub(super) more: isize,
    /// What `Evidence::Own` is.
    pub(super) own: Option<&'program Evidence>,
    /// The other place. `None` if nothing there is a type of a type parameter, such as `I.Item`.
    pub(super) outside: Option<Outside<'program>>,
}

impl<'program> Within<'program> {
    /// Code without type parameters and needs, in a place without them.
    pub(super) fn nothing(all: &'program Implementations<'program>) -> Self {
        Self {
            all,
            names: &[],
            types: &[],
            needs: &[],
            evidence: &[],
            more: 0,
            own: None,
            outside: None,
        }
    }

    /// What an implementation says, for these types and this evidence. `own` is the evidence for the
    /// implementation itself.
    pub(super) fn implementation(
        self,
        found: &'program Implementation,
        types: &'program [Ty],
        evidence: &'program [Evidence],
        own: Option<&'program Evidence>,
    ) -> Self {
        Self {
            names: &found.type_parameters,
            types,
            needs: &found.needs,
            evidence,
            more: 0,
            own,
            ..self
        }
    }

    /// The type in the other place. `None` if Core cannot say it there.
    pub(super) fn ty(&self, ty: &Ty) -> Option<Ty> {
        Some(match ty {
            Ty::Parameter(name) => {
                let position = self.names.iter().position(|other| other == name);
                let stands_for = position.and_then(|position| self.types.get(position));
                stands_for.unwrap_or(ty).clone()
            }
            Ty::Associated(associated) => self.associated(associated)?,
            Ty::Named {
                id,
                name,
                arguments,
            } => Ty::Named {
                id: *id,
                name: name.clone(),
                arguments: self.types(arguments)?,
            },
            Ty::Effect {
                id,
                name,
                arguments,
            } => Ty::Effect {
                id: *id,
                name: name.clone(),
                arguments: self.types(arguments)?,
            },
            Ty::Array(element) => Ty::Array(Box::new(self.ty(element)?)),
            Ty::Tuple(parts) => Ty::Tuple(self.types(parts)?),
            Ty::Row(effects) => self.row(effects)?,
            Ty::Function {
                parameters,
                result,
                effects,
            } => Ty::Function {
                parameters: self.types(parameters)?,
                result: Box::new(self.ty(result)?),
                effects: Box::new(self.ty(effects)?),
            },
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never => ty.clone(),
        })
    }

    pub(super) fn types(&self, all: &[Ty]) -> Option<Box<[Ty]>> {
        all.iter().map(|ty| self.ty(ty)).collect()
    }

    /// A type parameter can stand for several effects, and each effect is there once.
    fn row(&self, effects: &[Ty]) -> Option<Ty> {
        let mut found: Vec<Ty> = Vec::new();
        for effect in effects {
            let effect = self.ty(effect)?;
            let effects = if let Ty::Row(effects) = effect {
                effects.into_vec()
            } else {
                vec![effect]
            };
            for effect in effects {
                if !found.contains(&effect) {
                    found.push(effect);
                }
            }
        }
        Some(Ty::Row(found.into()))
    }

    /// `Self.Item`, which the evidence for `Self` knows.
    fn associated(&self, associated: &Associated) -> Option<Ty> {
        let Associated { of, path, name } = associated;
        let Some(position) = self.names.iter().position(|other| other == of) else {
            return Some(Ty::Associated(associated.clone()));
        };
        let (first, path) = path.split_first()?;
        let is_it = |need: &Need| need.parameter == position && need.of == *first;
        let need = self.needs.iter().position(is_it)?;
        self.chosen(self.evidence.get(need)?, path, name)
    }

    /// The type `name` that some evidence chooses, at the end of the traits in `path`.
    fn chosen(&self, evidence: &Evidence, path: &[ItemId], name: &str) -> Option<Ty> {
        match self.follow(evidence, path)? {
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => {
                let found = self.all.get(&id)?;
                let mut chosen = found.types.iter();
                let chosen = chosen.find(|chosen| chosen.name == name)?;
                self.implementation(found, &types, &evidence, None)
                    .ty(&chosen.ty)
            }
            Evidence::Parameter { position, path } => {
                let Outside { names, needs } = self.outside?;
                let need = needs.get(position)?;
                Some(Ty::Associated(Associated {
                    of: names.get(need.parameter)?.clone(),
                    path: [&[need.of], &path[..]].concat().into(),
                    name: name.to_owned(),
                }))
            }
            Evidence::Own => None,
        }
    }

    /// The evidence for the last of the traits in `path`, of which the first is required by the
    /// trait of `evidence`, and each other one by the one before it.
    fn follow(&self, evidence: &Evidence, path: &[ItemId]) -> Option<Evidence> {
        let mut at = evidence.clone();
        for of in path {
            at = match &at {
                Evidence::Implementation {
                    id,
                    types,
                    evidence,
                } => {
                    let found = self.all.get(id)?;
                    let mut required = found.required.iter();
                    let required = required.find(|required| required.of == *of)?;
                    let within = self.implementation(found, types, evidence, Some(&at));
                    within.evidence(&required.evidence)?
                }
                Evidence::Parameter { position, path } => Evidence::Parameter {
                    position: *position,
                    path: [&path[..], &[*of]].concat().into(),
                },
                Evidence::Own => return None,
            };
        }
        Some(at)
    }

    /// The evidence in the other place.
    pub(super) fn evidence(&self, evidence: &Evidence) -> Option<Evidence> {
        match evidence {
            Evidence::Parameter { position, path } => match self.evidence.get(*position) {
                Some(found) => self.follow(found, path),
                None => Some(Evidence::Parameter {
                    position: self.moved(*position)?,
                    path: path.clone(),
                }),
            },
            Evidence::Implementation {
                id,
                types,
                evidence,
            } => Some(Evidence::Implementation {
                id: *id,
                types: self.types(types)?,
                evidence: self.all_evidence(evidence)?,
            }),
            Evidence::Own => self.own.cloned(),
        }
    }

    pub(super) fn all_evidence(&self, all: &[Evidence]) -> Option<Box<[Evidence]>> {
        all.iter().map(|evidence| self.evidence(evidence)).collect()
    }

    /// The position of evidence that comes after that of the needs.
    pub(super) fn moved(&self, position: usize) -> Option<usize> {
        position.checked_add_signed(self.more)
    }

    pub(super) fn used(&self, used: &Used) -> Option<Used> {
        Some(Used {
            function: used.function,
            types: self.types(&used.types)?,
            evidence: self.all_evidence(&used.evidence)?,
            member: used.member.clone(),
        })
    }
}
