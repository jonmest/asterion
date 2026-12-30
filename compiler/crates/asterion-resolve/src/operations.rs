//! The operations of an effect (EFF-01, EFF-02).

use std::iter;

use asterion_diag::Report;
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::ast;

use crate::lowering::Lowering;
use crate::signature::{FunctionSignature, Generic};
use crate::source_map::Parent;

/// An operation of an effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    /// Its name.
    pub name: Symbol,
    /// Its own type parameters (EFF-02). Their positions come after those of the effect and of the
    /// operations before it, so that a position has one meaning in the whole effect.
    pub generics: Vec<Generic>,
    /// Its parameters, result, and effects.
    pub function: FunctionSignature,
    /// Its place.
    pub node: NodeId,
    /// What `deriving (Remote)` sends for it, so that those types need to be sent (PRG-20).
    pub sent: Sent,
    /// Whether `deriving (Remote( ))` names it as an operation that only reads (PRG-21).
    pub only_reads: bool,
}

/// What another program gets of an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// The effect has no `deriving (Remote)`, or the operation cannot be sent.
    Nothing,
    /// Its parameters, and its result and failure in one answer (PRG-20).
    Answer,
    /// Its parameters, and each value of its result `Feed[T]` (PRG-24).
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
            self.refuse_defaults(function);
            let mut signature = self.function(function, &Parent::File);
            for parameter in &mut signature.parameters {
                parameter.default = None;
            }
            operations.push(Operation {
                name: self.symbol(&name),
                generics,
                function: signature,
                node: self.node(name),
                sent: Sent::Nothing,
                only_reads: false,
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
        self.refuse_needs_of_self(list.as_ref());
        self.add_type_params(list.as_ref());
        self.generics(list.as_ref())
    }
}
