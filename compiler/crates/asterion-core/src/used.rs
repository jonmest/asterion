//! Removes what a program never uses, so that a target does not have to look at it.

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::traits::{Evidence, Implementation, Used};
use crate::tree::{Body, Expr, Function, Program};

impl Program {
    /// The program with only what its tests need.
    #[must_use]
    pub fn for_tests(self) -> Self {
        Self { main: None, ..self }.only_used()
    }

    /// The program with only what `main` needs.
    #[must_use]
    pub fn for_main(self) -> Self {
        Self {
            tests: Vec::new(),
            ..self
        }
        .only_used()
    }

    /// Keeps the functions and implementations that `main` or a test can reach. Everything that is
    /// left is in the same order as before. Traits only describe, so all of them stay.
    fn only_used(mut self) -> Self {
        let mut search = Search::new(&self);
        for test in &self.tests {
            search.body(&test.body);
        }
        if let Some(start) = &self.main {
            search.left.push(start.function);
            for failure in &start.failures {
                search.used(&failure.text);
            }
        }
        let used = search.finish();
        self.functions
            .retain(|function| used.contains(&function.id));
        self.values.retain(|value| used.contains(value));
        self.foreign.retain(|foreign| used.contains(&foreign.id));
        self.implementations
            .retain(|implementation| used.contains(&implementation.id));
        self
    }
}

/// The search for everything that is used.
pub(crate) struct Search<'program> {
    functions: UnorderedMap<ItemId, &'program Function>,
    implementations: UnorderedMap<ItemId, &'program Implementation>,
    found: UnorderedSet<ItemId>,
    /// What was found, but not looked into yet.
    left: Vec<ItemId>,
}

impl<'program> Search<'program> {
    pub(crate) fn new(program: &'program Program) -> Self {
        let mut functions = UnorderedMap::default();
        for function in &program.functions {
            functions.insert(function.id, function);
        }
        let mut implementations = UnorderedMap::default();
        for implementation in &program.implementations {
            implementations.insert(implementation.id, implementation);
        }
        Self {
            functions,
            implementations,
            found: UnorderedSet::default(),
            left: Vec::new(),
        }
    }

    pub(crate) fn finish(mut self) -> UnorderedSet<ItemId> {
        while let Some(item) = self.left.pop() {
            if !self.found.insert(item) {
                continue;
            }
            if let Some(function) = self.functions.get(&item).copied() {
                self.body(&function.body);
            }
            if let Some(implementation) = self.implementations.get(&item).copied() {
                self.implementation(implementation);
            }
        }
        self.found
    }

    pub(crate) fn body(&mut self, body: &Body) {
        for (_, expr) in body.expressions.iter() {
            if let Expr::Call { used, .. } | Expr::Function(used) = expr {
                self.used(used);
            }
            if let Expr::Value(value) = expr {
                self.left.push(*value);
            }
            if let Expr::Perform { evidence, .. } = expr {
                for evidence in evidence {
                    self.evidence(evidence);
                }
            }
        }
    }

    /// All functions of an implementation stay together, because a call through a type parameter
    /// does not say which implementation it reaches.
    fn implementation(&mut self, implementation: &Implementation) {
        for member in &implementation.functions {
            self.used(&member.used);
        }
        for required in &implementation.required {
            self.evidence(&required.evidence);
        }
    }

    fn used(&mut self, used: &Used) {
        // Otherwise, the function comes from an implementation, which is found where the evidence
        // for it is created.
        if used.member.is_none() {
            self.left.push(used.function);
        }
        for evidence in &used.evidence {
            self.evidence(evidence);
        }
    }

    fn evidence(&mut self, evidence: &Evidence) {
        if let Evidence::Implementation { id, evidence, .. } = evidence {
            self.left.push(*id);
            for evidence in evidence {
                self.evidence(evidence);
            }
        }
    }
}
