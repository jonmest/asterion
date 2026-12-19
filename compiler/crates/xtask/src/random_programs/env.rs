//! The environment available to generated expressions.

use super::features::Features;
use super::numbers::Random;
use super::types::{Decls, Type};

/// A function that generated expressions may call.
#[derive(Clone)]
pub(crate) struct Sig {
    pub(crate) name: String,
    pub(crate) params: Vec<Type>,
    pub(crate) return_ty: Type,
}

/// State shared while one expression or main body is generated.
pub(crate) struct Ctx<'program> {
    pub(crate) rng: &'program mut Random,
    pub(crate) features: Features,
    pub(crate) decls: &'program Decls,
    pub(crate) callables: &'program [Sig],
    locals: usize,
}

impl<'program> Ctx<'program> {
    /// Makes a context with a fresh local counter.
    pub(crate) fn new(
        rng: &'program mut Random,
        features: Features,
        decls: &'program Decls,
        callables: &'program [Sig],
    ) -> Self {
        Self {
            rng,
            features,
            decls,
            callables,
            locals: 0,
        }
    }

    /// A local name that is new in this expression.
    pub(crate) fn fresh(&mut self) -> String {
        let name = format!("x{}", self.locals);
        self.locals += 1;
        name
    }
}

/// Variables in scope, grouped by their type.
#[derive(Clone, Default)]
pub(crate) struct Env {
    entries: Vec<(Type, Vec<String>)>,
}

impl Env {
    /// An environment with no variables.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Adds a variable of type `ty`.
    pub(crate) fn add(&mut self, ty: Type, name: &str) {
        for (known, names) in &mut self.entries {
            if *known == ty {
                names.push(name.to_owned());
                return;
            }
        }
        self.entries.push((ty, vec![name.to_owned()]));
    }

    /// A random variable of type `ty`, if there is one.
    pub(crate) fn pick(&self, rng: &mut Random, ty: &Type) -> Option<String> {
        for (known, names) in &self.entries {
            if known == ty && !names.is_empty() {
                let at = usize::try_from(rng.below(u64::try_from(names.len()).unwrap_or(1)))
                    .unwrap_or(0);
                return names.get(at).cloned();
            }
        }
        None
    }

    /// A variable of type `ty` with some probability, or `None`.
    pub(crate) fn maybe_pick(&self, rng: &mut Random, ty: &Type) -> Option<String> {
        if rng.below(10) < 5 {
            self.pick(rng, ty)
        } else {
            None
        }
    }
}
