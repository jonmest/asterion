//! The arguments of a call next to the parameters of its function, to say which one is missing, too
//! many, or in the wrong place (EXP-08, ARC-22).

use std::mem;

use asterion_diag::{Diagnostic, Difference, Item, List, Part, Report, Side};
use asterion_resolve::{Argument, Expr};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::calls::{Call, Callable};
use crate::code::closures;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Comparison;

/// How a call has another number of arguments than its function needs.
pub(super) struct WrongNumber {
    pub(super) message: String,
    /// The first argument that no parameter is left for, or the parameters without an argument.
    pub(super) problem: Problem,
}

pub(super) enum Problem {
    Extra(usize),
    Missing(Vec<usize>),
}

impl WrongNumber {
    pub(super) fn is_missing(&self) -> bool {
        matches!(self.problem, Problem::Missing(_))
    }
}

/// Pairs of an argument and a parameter that belong together, by their positions.
type Pairs = Vec<Pair>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pair {
    argument: usize,
    parameter: usize,
}

/// The parameters with a default value that a call does not give by their names.
fn left_out(callable: &Callable, arguments: &[Argument]) -> Vec<usize> {
    let names = callable.names.as_deref().unwrap_or_default();
    let is_left = |position: &usize| {
        let name = names.get(*position).copied();
        let is_given = arguments.iter().any(|one| one.label == name);
        name.is_some() && callable.default_of(*position).is_some() && !is_given
    };
    (0..callable.parameters.len()).filter(is_left).collect()
}

impl Checker<'_, '_> {
    /// Reports a wrong number of arguments. The types of the arguments, which were just checked,
    /// say which one is missing or too many.
    pub(super) fn report_wrong_number(
        &mut self,
        call: &Call<'_>,
        callable: &Callable,
        wrong: WrongNumber,
    ) {
        let pairs = self.pairs(callable, call.arguments, call.taken);
        let report = match wrong.problem {
            Problem::Extra(first) => {
                let extra = pairs.and_then(|pairs| {
                    let is_complete = pairs.len() + call.taken == callable.parameters.len();
                    let is_paired = |at: &usize| pairs.iter().any(|pair| pair.argument == *at);
                    let mut others = (0..call.arguments.len()).filter(|at| !is_paired(at));
                    others.next().filter(|_| is_complete)
                });
                let extra = extra.unwrap_or(first);
                let Some(argument) = call.arguments.get(extra) else {
                    return;
                };
                let place = self.place(argument.node);
                let report = Report::new(SpecRule::EXP_08, place, wrong.message);
                self.about_extra(report, callable, call.arguments, extra)
            }
            Problem::Missing(by_order) => {
                let fits = pairs.filter(|pairs| pairs.len() == call.arguments.len());
                let missing = fits.map_or(by_order, |pairs| {
                    let is_paired = |at: &usize| pairs.iter().any(|pair| pair.parameter == *at);
                    let parameters = call.taken..callable.parameters.len();
                    parameters.filter(|at| !is_paired(at)).collect()
                });
                let place = self.place(self.node(call.id));
                let report = Report::new(SpecRule::EXP_08, place, wrong.message);
                self.about_missing(report, callable, call, &missing)
            }
        };
        self.report(report);
    }

    /// Adds to a report about one argument too many what the call may have meant.
    fn about_extra(
        &mut self,
        mut report: Report,
        callable: &Callable,
        arguments: &[Argument],
        extra: usize,
    ) -> Report {
        let is_function = arguments.last().is_some_and(|last| {
            matches!(self.body.expressions[last.value].content, Expr::Closure(_))
        });
        if is_function && callable.name.is_some_and(|name| self.text(name) == "sort") {
            report = report.note(
                "write `sort_by(fn(item) item.name)` to sort by one part of each element, or \
                 `sort_with(fn(a, b) ...)` to compare two of them",
            );
        } else if let Some(name) = self.name_with_default(callable, arguments, extra) {
            report = report.note(format!(
                "an argument for a parameter with a default value needs its name, as in `{name}: \
                 ...`"
            ));
        }
        let last = arguments.last();
        let last = last.and_then(|last| self.block_form(last.value));
        if let Some(note) = last.and_then(closures::last_argument_note) {
            report = report.note(note);
        }
        report
    }

    /// A parameter with a default value that a call does not give, but could: the first one that the
    /// argument `extra` fits, or else the first of all.
    fn name_with_default(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        extra: usize,
    ) -> Option<String> {
        let left = left_out(callable, arguments);
        let argument = arguments.get(extra);
        let fitting = argument.and_then(|argument| self.fitting(callable, &left, argument));
        let position = fitting.or_else(|| left.first().copied())?;
        Some(self.text(*callable.names.as_ref()?.get(position)?))
    }

    /// The first of the parameters `left` that an argument fits.
    fn fitting(
        &mut self,
        callable: &Callable,
        left: &[usize],
        argument: &Argument,
    ) -> Option<usize> {
        let found = self.argument_type(argument)?;
        let mut left = left.iter().copied();
        left.find(|position| {
            let wanted = callable.parameters.get(*position);
            wanted
                .is_some_and(|wanted| self.unifier.compare(*wanted, found) != Comparison::Different)
        })
    }

    /// Reports `in_memory(files)`, where the files went to the parameter for the code because they
    /// have no name. `None` if they fit no parameter with a default value.
    // [EXP-08]
    fn without_its_name(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        at: &[usize],
    ) -> Option<Report> {
        let argument = arguments.first().filter(|first| first.label.is_none())?;
        let taken_for = *callable.parameters.get(*at.first()?)?;
        if !matches!(self.unifier.get(taken_for), Ty::Function(_)) {
            return None;
        }
        let position = self.fitting(callable, &left_out(callable, arguments), argument)?;
        let (function, name) = (
            self.text(callable.name?),
            self.text(*callable.names.as_ref()?.get(position)?),
        );
        let message = format!(
            "this argument needs its name, because `{name}` of `{function}` has a default value: \
             write `{name}: ...`"
        );
        Some(Report::new(
            SpecRule::EXP_08,
            self.place(argument.node),
            message,
        ))
    }

    /// Adds to a report which parameters have no argument. With one, or without any argument, a
    /// sentence for each says it all.
    fn about_missing(
        &self,
        report: Report,
        callable: &Callable,
        call: &Call<'_>,
        missing: &[usize],
    ) -> Report {
        if missing.len() > 1
            && !call.arguments.is_empty()
            && let Some(difference) = self.next_to_parameters(callable, call, missing)
        {
            return report.difference(difference);
        }
        let parameters = missing.iter();
        let parameters = parameters.filter_map(|at| self.parameter_text(callable, *at));
        parameters.fold(report, |report, parameter| {
            report.note(format!("`{parameter}` is missing"))
        })
    }

    /// `name: Type`, for a parameter with a name.
    fn parameter_text(&self, callable: &Callable, position: usize) -> Option<String> {
        let names = callable.names.as_ref();
        let name = self.text(*names?.get(position)?);
        let ty = self.writer().text(*callable.parameters.get(position)?);
        Some(format!("{name}: {ty}"))
    }

    /// The type of an argument that was just checked, unless it is a closure, whose parameters
    /// can have any type.
    fn argument_type(&self, argument: &Argument) -> Option<TyId> {
        let content = &self.body.expressions[argument.value].content;
        if matches!(content, Expr::Closure(_) | Expr::Error(_)) {
            return None;
        }
        self.found.type_of(argument.value)
    }

    /// Pairs the arguments with the parameters whose types they fit, in the order of both, so that
    /// as many as possible have one. `None` if arguments have names or parameters have default
    /// values, which say it better. The value before a dot has the first `taken` parameters.
    fn pairs(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        taken: usize,
    ) -> Option<Pairs> {
        let has_names = arguments.iter().any(|argument| argument.label.is_some());
        if has_names || callable.has_defaults() {
            return None;
        }
        let types: Vec<_> = arguments
            .iter()
            .map(|argument| self.argument_type(argument))
            .collect();
        let mut fits = |argument: usize, parameter: usize| {
            let (Some(found), Some(wanted)) =
                (types.get(argument), callable.parameters.get(parameter))
            else {
                return false;
            };
            let Some(found) = *found else {
                return matches!(self.unifier.get(*wanted), Ty::Function(_));
            };
            parameter >= taken && self.unifier.compare(*wanted, found) != Comparison::Different
        };
        // `best` is the longest pairing of the arguments so far with the parameters before each
        // position.
        let count = callable.parameters.len();
        let mut best: Vec<Pairs> = vec![Vec::new(); count + 1];
        for argument in 0..arguments.len() {
            let mut next: Vec<Pairs> = vec![Vec::new()];
            for (parameter, before) in best.iter().take(count).enumerate() {
                let mut pairs = next.last().cloned().unwrap_or_default();
                if fits(argument, parameter) && before.len() + 1 > pairs.len() {
                    pairs.clone_from(before);
                    pairs.push(Pair {
                        argument,
                        parameter,
                    });
                }
                let without = best
                    .get(parameter + 1)
                    .filter(|all| all.len() >= pairs.len());
                next.push(without.cloned().unwrap_or(pairs));
            }
            best = next;
        }
        best.pop()
    }

    /// The call as the function needs it, and as it is written: each parameter with the type that
    /// it has and the type of its argument.
    fn next_to_parameters(
        &self,
        callable: &Callable,
        call: &Call<'_>,
        missing: &[usize],
    ) -> Option<Difference> {
        let names = callable.names.as_ref()?;
        let mut given = call.arguments.iter();
        let mut items = Vec::new();
        let parameters = names.iter().zip(&callable.parameters).enumerate();
        for (position, (name, ty)) in parameters.skip(call.taken) {
            let expected = self.writer().text(*ty);
            let name = format!("{}: ", self.text(*name));
            if missing.contains(&position) {
                let part = Part::Same(format!("{name}{expected}"));
                items.push(Item {
                    only: Some(Side::Expected),
                    part,
                });
                continue;
            }
            let found = given.next().and_then(|given| self.argument_type(given));
            items.push(argument_item(
                name,
                expected,
                found.map(|ty| self.writer().text(ty)),
            ));
        }
        let open = format!("{}(", self.text(callable.name?));
        let close = ")".to_owned();
        Some(Difference::new(
            Part::List(List { open, items, close }),
            None,
        ))
    }

    /// Checks the arguments of a call with `check`. If several of them do not fit only because they
    /// are in another order, one message says so instead of one for each.
    pub(super) fn find_swapped(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        at: &[usize],
        check: impl FnOnce(&mut Self),
    ) {
        let before = mem::take(&mut self.diagnostics);
        check(self);
        let mut found = mem::replace(&mut self.diagnostics, before);
        let places: Vec<_> = arguments
            .iter()
            .map(|argument| self.place(self.node(argument.value)))
            .collect();
        let is_wrong = |index: &usize| {
            let mut reports = found.iter().map(Diagnostic::report);
            let place = places.get(*index).copied();
            reports.any(|report| is_mismatch(report) && Some(report.location()) == place)
        };
        let wrong: Vec<_> = (0..arguments.len()).filter(is_wrong).collect();
        let has_names = arguments.iter().any(|argument| argument.label.is_some());
        if let Some(place) = places.first().filter(|_| wrong.contains(&0))
            && let Some(report) = self.without_its_name(callable, arguments, at)
        {
            found.retain(|other| !is_mismatch(other) || other.location() != *place);
            self.report(report);
        } else if wrong.len() > 1
            && !has_names
            && let Some(order) = self.order(callable, arguments, at, &wrong)
            && let Some(report) = self.swapped(callable, arguments, &order)
        {
            let all = wrong.iter().filter_map(|index| places.get(*index));
            let all: Vec<_> = all.copied().collect();
            found.retain(|report| !is_mismatch(report) || !all.contains(&report.location()));
            self.report(report);
        }
        self.diagnostics.append(found);
    }

    /// For each argument that does not fit, the parameter of another such argument that it does
    /// fit, if there is one for all of them.
    fn order(
        &mut self,
        callable: &Callable,
        arguments: &[Argument],
        at: &[usize],
        wrong: &[usize],
    ) -> Option<Pairs> {
        let mut order: Pairs = Vec::new();
        for argument in wrong {
            let found = self.argument_type(arguments.get(*argument)?);
            let mut fitting = wrong
                .iter()
                .filter_map(|other| at.get(*other))
                .filter(|to| {
                    let is_taken = order.iter().any(|pair| pair.parameter == **to);
                    let wanted = callable.parameters.get(**to);
                    !is_taken
                        && wanted.is_some_and(|wanted| match found {
                            Some(found) => {
                                self.unifier.compare(*wanted, found) != Comparison::Different
                            }
                            None => matches!(self.unifier.get(*wanted), Ty::Function(_)),
                        })
                });
            let parameter = *fitting.next()?;
            order.push(Pair {
                argument: *argument,
                parameter,
            });
        }
        Some(order)
    }

    fn swapped(
        &self,
        callable: &Callable,
        arguments: &[Argument],
        order: &[Pair],
    ) -> Option<Report> {
        let name = |parameter: usize| {
            let names = callable.names.as_ref()?;
            Some(format!("`{}`", self.text(*names.get(parameter)?)))
        };
        let function = match callable.name {
            Some(name) => format!("`{}`", self.text(name)),
            None => "this function".to_owned(),
        };
        let message = match order {
            [first, second] if name(first.parameter).is_some() => {
                let (first, second) = (name(second.parameter)?, name(first.parameter)?);
                format!("the arguments {first} and {second} of {function} are swapped")
            }
            [_, _] => format!("two arguments of {function} are swapped"),
            _ => format!("the arguments of {function} are in another order than its parameters"),
        };
        let (first, others) = order.split_first()?;
        let place = |pair: &Pair| {
            let argument = arguments.get(pair.argument)?;
            Some(self.place(self.node(argument.value)))
        };
        let mut report = Report::new(SpecRule::EXP_08, place(first)?, message);
        for pair in others {
            let ty = self
                .writer()
                .text(*callable.parameters.get(pair.parameter)?);
            let fits = match name(pair.parameter) {
                Some(name) => format!("this has the type of {name}, `{ty}`"),
                None => format!("this has the type `{ty}`, which another argument needs"),
            };
            report = report.label(place(pair)?, fits);
        }
        Some(report)
    }
}

/// An argument next to its parameter. Without a type of its own, as a closure, it fits.
fn argument_item(name: String, expected: String, found: Option<String>) -> Item {
    let part = match found {
        Some(actual) if actual != expected => {
            Part::Sequence(vec![Part::Same(name), Part::Changed { expected, actual }])
        }
        _ => Part::Same(format!("{name}{expected}")),
    };
    Item { only: None, part }
}

/// Whether a report says that the type of a value is not the one that is needed.
fn is_mismatch(report: &Report) -> bool {
    matches!(report.rule(), Some(SpecRule::TYP_15 | SpecRule::TYP_17))
}
