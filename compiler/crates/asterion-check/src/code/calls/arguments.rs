//! Which parameter each argument of a call is for, and checking the arguments (EXP-08, EXP-50).

use asterion_diag::Report;
use asterion_resolve::{Argument, Expr, ExprId};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::{self, Callable};
use crate::code::closures;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::TyId;

/// The parameter of each argument of a call, and the parameters that get their default value.
pub(super) struct Matched {
    pub(super) positions: Vec<usize>,
    pub(super) defaulted: Vec<usize>,
}

/// When the argument of a call is checked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
    First,
    Variants,
    Closures,
}

impl Checker<'_, '_> {
    /// Finds the parameter for each argument (EXP-08). The first `taken` parameters already have
    /// one. A block after the call is for the last parameter (EXP-50), and the other arguments
    /// without a name are for the parameters without a default value, in their order. Returns
    /// `None` after an error.
    pub(super) fn positions(
        &mut self,
        call: ExprId,
        callable: &Callable,
        arguments: &[Argument],
        taken: usize,
    ) -> Option<Matched> {
        let label = arguments.iter().find(|argument| argument.label.is_some());
        if let Some(label) = label
            && callable.names.is_none()
        {
            let message = "only functions that are declared with `fn` have names for arguments";
            self.fail(SpecRule::EXP_08, label.node, message);
            return None;
        }
        let expected = callable.parameters.len();
        let block = arguments
            .last()
            .filter(|last| last.label.is_none() && self.block_form(last.value).is_some());
        let last = expected.checked_sub(1).filter(|last| *last >= taken);
        let last = last.filter(|_| block.is_some());
        let names = callable.names.as_deref().unwrap_or_default();
        // A name before an argument without one takes its parameter from the order; after it, the
        // same parameter is given twice.
        let unnamed = arguments
            .iter()
            .rposition(|argument| argument.label.is_none());
        let by_label: Vec<usize> = arguments
            .iter()
            .take(unnamed.unwrap_or(0))
            .filter_map(|argument| names.iter().position(|name| Some(*name) == argument.label))
            .collect();
        let mut open = (taken..expected).filter(|position| {
            callable.default_of(*position).is_none()
                && Some(*position) != last
                && !by_label.contains(position)
        });
        let mut positions = Vec::new();
        let mut is_complete = true;
        for (index, argument) in arguments.iter().enumerate() {
            let is_block = last.is_some() && index + 1 == arguments.len();
            let position = match argument.label {
                Some(label) => self.labeled(callable, label, argument.node),
                None if is_block => last,
                None => {
                    let Some(position) = open.next() else {
                        let message = self.wrong_number(callable, arguments.len(), taken);
                        return self.too_many(callable, arguments, index, message);
                    };
                    Some(position)
                }
            };
            let Some(position) = position else {
                is_complete = false;
                continue;
            };
            if position < taken || positions.contains(&position) {
                self.given_twice(callable, position, argument.node);
                is_complete = false;
            }
            positions.push(position);
        }
        if !is_complete {
            return None;
        }
        self.leave_out(call, callable, positions, taken)
    }

    /// The parameters that `positions` leaves out get their default values; one without a default
    /// is an error.
    fn leave_out(
        &mut self,
        call: ExprId,
        callable: &Callable,
        positions: Vec<usize>,
        taken: usize,
    ) -> Option<Matched> {
        let left: Vec<_> = (taken..callable.parameters.len())
            .filter(|position| !positions.contains(position))
            .collect();
        let (defaulted, missing): (Vec<_>, Vec<_>) = left
            .into_iter()
            .partition(|position| callable.default_of(*position).is_some());
        if missing.is_empty() {
            return Some(Matched {
                positions,
                defaulted,
            });
        }
        let given = positions
            .iter()
            .filter(|position| callable.default_of(**position).is_none())
            .count();
        let message = self.wrong_number(callable, given, taken);
        self.report_missing(call, callable, &missing, message);
        None
    }

    fn given_twice(&mut self, callable: &Callable, position: usize, node: NodeId) {
        let names = callable.names.as_ref();
        let name = names.and_then(|names| names.get(position));
        let name = name.map_or(String::new(), |name| self.text(*name));
        let message = format!("`{name}` is given twice");
        self.fail(SpecRule::EXP_08, node, message);
    }

    /// Reports the argument at `extra`, which no parameter is left for.
    fn too_many(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        extra: usize,
        message: String,
    ) -> Option<Matched> {
        let node = arguments.get(extra)?.node;
        let mut report = Report::new(SpecRule::EXP_08, self.place(node), message);
        let last = arguments
            .last()
            .and_then(|last| self.block_form(last.value));
        if let Some(note) = last.and_then(closures::last_argument_note) {
            report = report.note(note);
        }
        if callable.has_defaults() {
            report = report.note(
                "a parameter with a default value is given only by its name, as in `kind: Main`",
            );
        }
        if report.notes().is_empty() {
            report =
                report.note("remove an argument, or add a parameter or field where it is declared");
        }
        self.report(report);
        None
    }

    fn labeled(&mut self, callable: &Callable, label: Symbol, node: NodeId) -> Option<usize> {
        let text = self.text(label);
        let names = callable.names.as_deref().unwrap_or_default();
        let position = names.iter().position(|name| *name == label);
        if position.is_none() {
            let message = match callable.name {
                Some(name) => format!("`{}` has no parameter called `{text}`", self.text(name)),
                None => format!("there is no parameter called `{text}`"),
            };
            let report = Report::new(SpecRule::EXP_08, self.place(node), message);
            let names = names.iter().map(|name| self.text(*name));
            let report = asterion_resolve::did_you_mean(report, &text, names);
            self.report(report);
        }
        position
    }

    fn wrong_number(&self, callable: &Callable, found: usize, taken: usize) -> String {
        let name = match callable.name {
            Some(name) => format!("`{}`", self.text(name)),
            None => "this function".to_owned(),
        };
        let without_default = (taken..callable.parameters.len())
            .filter(|position| callable.default_of(*position).is_none())
            .count();
        let needed = calls::count(without_default, "argument");
        let found = if found == 0 {
            "none".to_owned()
        } else {
            found.to_string()
        };
        let besides = if taken == 0 {
            ""
        } else {
            " besides the value before the dot"
        };
        format!("{name} needs {needed}{besides}, but gets {found}")
    }

    fn report_missing(
        &mut self,
        call: ExprId,
        callable: &Callable,
        missing: &[usize],
        message: String,
    ) {
        let mut report = Report::new(SpecRule::EXP_08, self.place(self.node(call)), message);
        for position in missing {
            let names = callable.names.as_ref();
            let name = names.and_then(|names| names.get(*position));
            if let (Some(name), Some(ty)) = (name, callable.parameters.get(*position)) {
                let (name, ty) = (self.text(*name), self.writer().text(*ty));
                report = report.note(format!("`{name}: {ty}` is missing"));
            }
        }
        if report.notes().is_empty() {
            report = report.note("write one argument for each parameter");
        }
        self.report(report);
    }

    pub(super) fn check_arguments(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        at: &[usize],
    ) {
        let turns: Vec<_> = arguments
            .iter()
            .zip(at)
            .map(|(argument, position)| {
                let parameter = callable.parameters.get(*position).copied();
                self.turn(argument.value, parameter)
            })
            .collect();
        for turn in [Turn::First, Turn::Variants, Turn::Closures] {
            if turn == Turn::Variants {
                self.use_written_parameters(&callable.parameters, arguments, at);
                self.decide_effects(callable.row);
            }
            for ((argument, position), when) in arguments.iter().zip(at).zip(&turns) {
                if *when != turn {
                    continue;
                }
                let names = callable.names.as_ref();
                let because = Because::Argument {
                    function: callable.name,
                    parameter: names.and_then(|names| names.get(*position)).copied(),
                    callee: callable.item,
                    position: *position,
                };
                if callable.local.get(*position) == Some(&false) {
                    self.found.passed.kept.insert(argument.value);
                }
                let is_task = *position == 1
                    && callable
                        .item
                        .is_some_and(|item| self.context.is_task_starter(item));
                if is_task {
                    self.found.passed.tasks.insert(argument.value);
                }
                let ty = callable.parameters.get(*position);
                let want = ty.map(|ty| Want { ty: *ty, because });
                self.expr(argument.value, want);
                self.settle_associated_types();
            }
        }
    }

    /// When an argument is checked. Closures come last, because the other arguments say what their
    /// parameters are (TYP-41). Variants that are written by name alone come before them, but
    /// after the other arguments and the effects of the call if those say what type they belong to
    /// (TYP-40).
    fn turn(&self, argument: ExprId, parameter: Option<TyId>) -> Turn {
        if matches!(self.body.expressions[argument].content, Expr::Closure(_)) {
            return Turn::Closures;
        }
        let is_known = parameter.is_none_or(|ty| self.unifier.variables_in(ty).is_empty());
        if !is_known && self.waits_for_type(argument) {
            return Turn::Variants;
        }
        Turn::First
    }
}
