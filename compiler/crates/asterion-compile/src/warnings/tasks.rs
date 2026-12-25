//! Tasks that use a handler that goes on after `resume`, which they cannot reach (EFF-58).

use asterion_core::{CodeOf, HandlerOf, Program, Unreachable};
use asterion_diag::{Diagnostics, Location, Report};
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::project::lower::LoweredAll;

/// An error for each of them. `program` has all that it reaches, and `lowered` says where the code of the
/// program itself is.
pub(crate) fn errors(
    program: &Program,
    lowered: &LoweredAll,
    async_effect: Option<ItemId>,
) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    for problem in program.unreachable_handlers(async_effect) {
        if let Some(report) = report(program, lowered, &problem) {
            diagnostics.error(report);
        }
    }
    diagnostics
}

fn report(program: &Program, lowered: &LoweredAll, problem: &Unreachable) -> Option<Report> {
    let item = match problem.code {
        CodeOf::Function(item) => item,
        CodeOf::Test(position) => *lowered.tests.get(position)?,
    };
    let places = lowered.places.get(&item)?;
    let place = |expression| Some(Location::node(item, *places.get(&expression)?));
    let effect = &problem.effect;
    let used = place(problem.used)?;
    let message = match problem.handler {
        HandlerOf::Handle(_) => format!(
            "a task uses `{effect}` here, but the `handle` for it goes on after `resume`, and a task \
             cannot reach such a handler"
        ),
        HandlerOf::Function(function) => {
            let mut functions = program.functions.iter();
            let function = functions.find(|found| found.id == function)?;
            format!(
                "a task uses `{effect}` here, but `{}` handles it and goes on after `resume`, and a \
                 task cannot reach such a handler",
                function.name
            )
        }
    };
    let mut report = Report::new(SpecRule::EFF_58, used, message);
    if let HandlerOf::Handle(handle) = problem.handler
        && let Some(place) = place(handle)
    {
        report = report.label(place, "this `handle`");
    }
    Some(report.note(
        "put the `handle` inside of the function of the task, or let each clause end with \
         `resume(...)` and keep what it collects in a `mut` variable",
    ))
}
