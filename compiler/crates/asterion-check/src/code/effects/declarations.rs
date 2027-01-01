//! The effects of declarations: the operations of an effect (EFF-02, EFF-44), and what a function
//! says that it does, or leaves out.

use std::mem;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{FunctionSignature, Operation, ParamId, Row, Signature, SignatureKind};
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::generics;
use crate::context::Context;
use crate::declaration;
use crate::traits::bounds;
use crate::traits::evidence::remote;
use crate::types::display::Writer;
use crate::types::parameters;
use crate::types::ty::{TyId, Types};
use crate::types::unify::{Origin, VariableKind};
use crate::types::written;
use crate::types::written::Written;

/// An operation can fail, but has no other effects (EFF-44).
fn check_operation(
    item: ItemId,
    operation: &Operation,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    let row = &operation.function.effects;
    let mut effects = row.effects.iter();
    let other = effects.find(|effect| context.fail() != Some(effect.effect));
    let node = match (other, row.variable) {
        (Some(effect), _) => effect.node,
        (None, Some(_)) => operation.node,
        (None, None) => return,
    };
    let message = "an operation can have only the effect `Fail`";
    let report = Report::new(SpecRule::EFF_44, Location::node(item, node), message);
    diagnostics.error(report.note(
        "leave out the other effects here, and write them at the function with the `handle`",
    ));
}

/// The report about an operation that can fail in several ways. `Err(error)` after
/// `resume` could not say which one it means (EFF-44).
fn several_failures(
    item: ItemId,
    operation: &Operation,
    signature: &Signature,
    context: &Context<'_>,
) -> Option<Report> {
    let mut types = Types::default();
    let arguments = declaration::own_parameters(item, signature, context, &mut types);
    let all = generics::all_generics(signature);
    let source = generics::source(signature, &all, &arguments);
    let failures = operation.function.effects.effects.iter();
    let mut failures = failures.filter(|effect| context.fail() == Some(effect.effect));
    let first = failures.next()?;
    let mut read = |effect| {
        Written::silent(*context, item, &mut types, |written| {
            written.effect(effect, source)
        })
    };
    let one = read(first);
    let (second, other) = failures
        .map(|failure| (failure, read(failure)))
        .find(|(_, ty)| *ty != one)?;
    let writer = Writer {
        context: *context,
        generics: &all,
        types: &types,
    };
    let name = context.text(operation.name);
    let message = format!(
        "`{name}` has the effects `{}` and `{}`, but an operation has at most one `Fail`",
        writer.text(one),
        writer.text(other)
    );
    let report = Report::new(SpecRule::EFF_44, Location::node(item, second.node), message);
    // A name for several effects has one place for both (EFF-37).
    let report = if first.node == second.node {
        report
    } else {
        report.label(Location::node(item, first.node), "the first one")
    };
    Some(report.note(
        "make one type of both, as in `type Problem = SoldOut | Broken(String)`, and write \
         `Fail[Problem]`",
    ))
}

/// Checks the effects and the type parameters of operations (EFF-02, EFF-44). The bounds of type
/// parameters are those of functions.
pub(crate) fn check(
    item: ItemId,
    signature: &Signature,
    context: &Context<'_>,
    diagnostics: &mut Diagnostics,
) {
    if let SignatureKind::Effect(operations) = &signature.kind {
        for operation in operations {
            check_operation(item, operation, context, diagnostics);
            if let Some(report) = several_failures(item, operation, signature, context) {
                diagnostics.error(report);
            }
        }
        remote::check(item, signature, *context, diagnostics);
    }
    let all = generics::all_generics(signature);
    for (position, generic) in all.iter().enumerate().skip(signature.generics.len()) {
        let parameter = ParamId::new(position);
        let mut problem = bounds::problem_of_generic(generic, context);
        if problem.is_none() && generic.is_once {
            let message = written::not_supported("`once` is");
            problem = Some((generic.node, SpecRule::MODE_01, message));
        }
        if problem.is_none() && parameters::is_row_in(signature, parameter, context) {
            let what = "type parameters of operations that stand for effects are";
            let message = written::not_supported(what);
            problem = Some((generic.node, SpecRule::EFF_02, message));
        }
        problem = problem.or_else(|| declaration::bound_of_type(generic, context));
        if let Some((node, rule, message)) = problem {
            diagnostics.error(Report::new(rule, Location::node(item, node), message));
        }
    }
}

impl Checker<'_, '_> {
    /// The effects that the code of this function can have: any, for a `main` that leaves them out
    /// (PRG-78).
    pub(crate) fn own_effects(&mut self, function: &FunctionSignature) -> TyId {
        if function.finds_effects {
            let kind = VariableKind::Row;
            return self.unifier.variable(kind, Origin::Effects, NodeId::ROOT);
        }
        self.own_row(&function.effects)
    }

    /// The effects in the signature of this declaration.
    fn own_row(&mut self, row: &Row) -> TyId {
        let mut hidden = Diagnostics::default();
        let types = &self.signature.types;
        let before = self.found.named.len();
        let row = self.in_written(types, &mut hidden, |written, source| {
            written.row(row, source, NodeId::ROOT)
        });
        self.found.named.truncate(before);
        self.simplify(row, NodeId::ROOT)
    }

    /// Effects that are written in the code.
    pub(crate) fn written_row(&mut self, row: &Row, node: NodeId) -> TyId {
        let mut diagnostics = mem::take(&mut self.diagnostics);
        let types = &self.body.types;
        let row = self.in_written(types, &mut diagnostics, |written, source| {
            written.row(row, source, node)
        });
        self.diagnostics = diagnostics;
        self.simplify(row, node)
    }
}
