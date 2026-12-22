//! The whole type of a function of an implementation next to the one that the trait needs, if they
//! differ in more than one place (TYP-19, ARC-22).

use asterion_diag::Report;
use asterion_resolve::TypeId;
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use super::pairs::{Pair, Side};
use crate::checker;
use crate::code::calls;
use crate::traits::search::Search;
use crate::types::headline;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::Unifier;
use crate::types::written::{self, FunctionTypes, Source, Written};

/// The types of both functions. In the one of the trait, `Self` stands for the type of the
/// implementation.
pub(super) struct Both {
    /// The type parameters of the function of the implementation.
    pub(super) parameters: Vec<TyId>,
    /// What the type parameters of the function of the trait stand for.
    pub(super) arguments: Vec<TyId>,
    pub(super) found: FunctionTypes,
    pub(super) expected: FunctionTypes,
}

impl Pair<'_, '_> {
    /// Finds the types of both functions.
    pub(super) fn both(&self, unifier: &mut Unifier, around: Source<'_>, target: TypeId) -> Both {
        let (context, own, wanted) = (self.context, self.own, self.wanted);
        let parameters =
            checker::own_parameters(self.item, own.signature, &context, &mut unifier.types);
        let (outer, inner) = parameters.split_at(own.outer.min(parameters.len()));
        let target = Written::silent(context, self.item, &mut unifier.types, |written| {
            written.ty(
                target,
                Source {
                    arguments: outer,
                    ..around
                },
            )
        });
        let mut arguments = vec![target];
        arguments.extend(inner);
        let mut types = |item, side: Side<'_>, arguments: &[TyId]| {
            Written::silent(context, item, &mut unifier.types, |all| {
                let source = Source::new(side.signature, arguments);
                written::function_types(all, side.function, source)
            })
        };
        let found = types(self.item, own, &parameters);
        let expected = types(self.wanted_item, wanted, &arguments);
        // The mistakes that can come up here are those of the implementation, which reports them.
        let mut search = Search::new(context, own.signature, unifier);
        let mut simplify = |ty| {
            let simple = search.simplify(ty, NodeId::ROOT, &mut Vec::new());
            simple.unwrap_or(ty)
        };
        Both {
            found: found.change(&mut simplify),
            expected: expected.change(&mut simplify),
            parameters,
            arguments,
        }
    }

    /// Reports that the function has another number of parameters than the one of the trait.
    pub(super) fn report_count(&mut self, around: Source<'_>, target: TypeId) {
        let name = self.context.text(self.name);
        let of = self.context.text(self.of);
        let (own, wanted) = (self.own, self.wanted);
        let message = format!(
            "`{name}` has {}, but the trait `{of}` needs {}",
            calls::count(own.function.parameters.len(), "parameter"),
            wanted.function.parameters.len()
        );
        let place = self.context.name_of(self.item);
        let report = Report::new(SpecRule::TYP_19, place, message);
        if own.generics().len() != wanted.generics().len() {
            return self.add(report);
        }
        let mut unifier = Unifier::default();
        let both = self.both(&mut unifier, around, target);
        let (expected, found) = whole(&mut unifier, &both);
        let compared = headline::compare(&self.writer(&unifier), expected, found);
        self.add(report.difference(compared));
    }

    /// Reports that several types of the function differ from those of the trait.
    pub(super) fn report_types(&mut self, unifier: &mut Unifier, both: &Both) {
        let name = format!("`{}`", self.context.text(self.name));
        let (expected, found) = whole(unifier, both);
        let place = self.context.name_of(self.item);
        let writer = self.writer(unifier);
        let report = headline::needed_function(&writer, &name, [expected, found], place);
        self.add(report);
    }
}

/// Both functions as types that differ only in their parameters and results: whether an argument is
/// kept, and the effects, have messages of their own.
fn whole(unifier: &mut Unifier, both: &Both) -> (TyId, TyId) {
    let row = unifier.types.pure();
    let mut whole = |types: &FunctionTypes| {
        // The way in which each type is written without a word before it (MODE-41).
        let parameters = types.parameters.iter();
        let local = parameters.map(|ty| matches!(unifier.types.get(*ty), Ty::Function(_)));
        let function = Function {
            local: local.collect(),
            parameters: types.parameters.clone(),
            result: types.result,
            row,
        };
        unifier.types.add(Ty::Function(function))
    };
    (whole(&both.expected), whole(&both.found))
}
