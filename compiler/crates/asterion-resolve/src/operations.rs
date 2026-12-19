//! The operations of an effect (EFF-01, EFF-02).

use std::iter;

use asterion_diag::Report;
use asterion_spec::SpecRule;
use asterion_syntax::ast;

use crate::lowering::Lowering;
use crate::signature::{Generic, Operation};
use crate::source_map::Parent;

/// What another program gets of an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// The effect has no `deriving (Remote)`, or the operation cannot be sent.
    Nothing,
    /// Its parameters, and its result and failure in one answer (PRG-20).
    Answer,
    /// Its parameters, and each value of its result `Stream[T]` (PRG-24).
    Values,
}

impl Lowering<'_> {
    pub(crate) fn operations(&mut self, list: Option<ast::MemberList>) -> Vec<Operation> {
        let list = list.into_iter().flat_map(|list| list.functions());
        let functions: Vec<ast::Fn> = list.collect();
        let names = functions.iter().filter_map(ast::Fn::name);
        self.check_unique("operations", names);
        let of_effect = self.type_params.len();
        // Nothing is called like this, so the type parameters of an earlier operation keep their
        // positions, but cannot be used by name.
        let unusable = self.names.program.symbols.intern("");
        let mut operations = Vec::new();
        for function in &functions {
            let Some(name) = function.name() else {
                continue;
            };
            let earlier = self.type_params.len() - of_effect;
            self.type_params.truncate(of_effect);
            self.type_params.extend(iter::repeat_n(unusable, earlier));
            let generics = self.own_generics(function, of_effect);
            operations.push(Operation {
                name: self.symbol(&name),
                generics,
                function: self.function(function, &Parent::File),
                node: self.node(name),
                sent: Sent::Nothing,
            });
        }
        operations
    }

    /// The type parameters of an operation. They have other names than those of the effect.
    fn own_generics(&mut self, function: &ast::Fn, of_effect: usize) -> Vec<Generic> {
        let list = function.generics();
        let params = || list.iter().flat_map(ast::GenericParams::params);
        self.check_unique("type parameters", params().filter_map(|param| param.name()));
        let names: Vec<_> = params().filter_map(|param| param.name()).collect();
        for name in names {
            let symbol = self.symbol(&name);
            if self
                .type_params
                .iter()
                .take(of_effect)
                .any(|other| *other == symbol)
            {
                let message = format!(
                    "the effect already has a type parameter called `{}`",
                    name.text()
                );
                let report = Report::new(SpecRule::MOD_29, self.place(self.node(name)), message);
                self.diagnostics.error(report);
            }
        }
        self.add_type_params(list.as_ref());
        self.generics(list.as_ref())
    }
}
