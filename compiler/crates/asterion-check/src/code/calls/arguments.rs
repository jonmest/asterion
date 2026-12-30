//! Which parameter each argument of a call is for, and checking the arguments (EXP-08, EXP-50).

use asterion_diag::Report;
use asterion_resolve::{Argument, Expr, ExprId};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::compared::{Problem, WrongNumber};
use crate::code::calls::{self, Callable};
use crate::code::effects::operations::Destination;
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
    /// without a name are for the parameters without a default value, in their order. If there is one
    /// argument more than those, the first one is for the first parameter (EXP-66). Returns `None`
    /// after an error, and what is wrong with their number if that is still to be reported.
    pub(super) fn positions(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        taken: usize,
    ) -> Result<Matched, Option<WrongNumber>> {
        if self.has_unknown_names(callable, arguments) {
            return Err(None);
        }
        let expected = callable.parameters.len();
        let block = arguments
            .last()
            .filter(|last| last.label.is_none() && self.block_form(last.value).is_some());
        let last = expected.checked_sub(1).filter(|last| *last >= taken);
        let last = last.filter(|_| block.is_some());
        let mut open = open_positions(callable, arguments, taken, last).into_iter();
        let mut positions = Vec::new();
        let mut is_complete = true;
        for (index, argument) in arguments.iter().enumerate() {
            let is_block = last.is_some() && index + 1 == arguments.len();
            let position = match argument.label {
                Some(label) => self.labeled(callable, label, argument.node),
                None if is_block => last,
                None => {
                    let Some(position) = open.next() else {
                        return Err(Some(WrongNumber {
                            message: self.wrong_number(callable, arguments.len(), taken),
                            problem: Problem::Extra(index),
                        }));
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
            return Err(None);
        }
        self.leave_out(callable, positions, taken)
    }

    /// Reports names of arguments for a function whose parameters have none.
    fn has_unknown_names(&mut self, callable: &Callable, arguments: &[Argument]) -> bool {
        let label = arguments.iter().find(|argument| argument.label.is_some());
        let Some(label) = label.filter(|_| callable.names.is_none()) else {
            return false;
        };
        let message = "only functions that are declared with `fn` have names for arguments";
        self.fail(SpecRule::EXP_08, label.node, message);
        true
    }

    /// The parameters that `positions` leaves out get their default values; one without a default
    /// is an error.
    fn leave_out(
        &self,
        callable: &Callable,
        positions: Vec<usize>,
        taken: usize,
    ) -> Result<Matched, Option<WrongNumber>> {
        let left: Vec<_> = (taken..callable.parameters.len())
            .filter(|position| !positions.contains(position))
            .collect();
        let (defaulted, missing): (Vec<_>, Vec<_>) = left
            .into_iter()
            .partition(|position| callable.default_of(*position).is_some());
        if missing.is_empty() {
            return Ok(Matched {
                positions,
                defaulted,
            });
        }
        let given = positions
            .iter()
            .filter(|position| callable.default_of(**position).is_none())
            .count();
        Err(Some(WrongNumber {
            message: self.wrong_number(callable, given, taken),
            problem: Problem::Missing(missing),
        }))
    }

    fn given_twice(&mut self, callable: &Callable, position: usize, node: NodeId) {
        let names = callable.names.as_ref();
        let name = names.and_then(|names| names.get(position));
        let name = name.map_or(String::new(), |name| self.text(*name));
        let message = format!("`{name}` is given twice");
        self.fail(SpecRule::EXP_08, node, message);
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
            let names: Vec<_> = names.iter().map(|name| self.text(*name)).collect();
            let report = asterion_resolve::did_you_mean(report, &text, names.iter().cloned());
            self.report(if report.notes().is_empty() && !names.is_empty() {
                report.note(format!("it has `{}`", names.join("`, `")))
            } else {
                report
            });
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

    pub(super) fn check_arguments(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        at: &[usize],
        failures: Destination,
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
                self.decide_effects(callable.row, failures);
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
        let argument = self.held_value(argument);
        let is_closure = matches!(self.body.expressions[argument].content, Expr::Closure(_));
        if is_closure || self.gap_closure(argument).is_some() {
            return Turn::Closures;
        }
        let is_known = parameter.is_none_or(|ty| self.unifier.variables_in(ty).is_empty());
        if !is_known && self.waits_for_type(argument) {
            return Turn::Variants;
        }
        Turn::First
    }
}

/// The parameters for the arguments without a name, in their order. `last` is the one for the block
/// after the call.
fn open_positions(
    callable: &Callable,
    arguments: &[Argument],
    taken: usize,
    last: Option<usize>,
) -> Vec<usize> {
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
    let open: Vec<usize> = (taken..callable.parameters.len())
        .filter(|position| {
            callable.default_of(*position).is_none()
                && Some(*position) != last
                && !by_label.contains(position)
        })
        .collect();
    let without_name = arguments.iter().filter(|one| one.label.is_none()).count();
    // One that has its argument by name does not wait for one without.
    let has_name = |position: &usize| {
        let name = names.get(*position).copied();
        name.is_some() && arguments.iter().any(|one| one.label == name)
    };
    let waiting = open.iter().filter(|position| !has_name(position)).count();
    let is_for_first = taken == 0
        && callable.default_of(0).is_some()
        && !by_label.contains(&0)
        && without_name > waiting + usize::from(last.is_some());
    is_for_first.then_some(0).into_iter().chain(open).collect()
}
