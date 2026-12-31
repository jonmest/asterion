//! Tasks that use a handler that goes on after `resume`, which they cannot reach (EFF-58), and variables that
//! a clause and the code under its `handle` both use through a call (EFF-33).

use asterion_core::{CodeOf, ExprId, HandlerOf, Program, SharedArguments, Unreachable};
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
    for problem in program.shared_arguments(async_effect) {
        if let Some(report) = shared(program, lowered, &problem) {
            diagnostics.error(report);
        }
    }
    diagnostics
}

/// The name of a function without the `impl Notes for Book` before it.
fn short(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Where code of the program itself is.
fn place(lowered: &LoweredAll, code: CodeOf, expression: ExprId) -> Option<Location> {
    let item = match code {
        CodeOf::Function(item) => item,
        CodeOf::Test(position) => *lowered.tests.get(position)?,
    };
    let places = lowered.places.get(&item)?;
    Some(Location::node(item, *places.get(&expression)?))
}

// [EFF-33]
fn shared(program: &Program, lowered: &LoweredAll, problem: &SharedArguments) -> Option<Report> {
    let place = |expression| place(lowered, problem.code, expression);
    let variable = problem.variable.as_ref();
    let variable = variable.map_or("a variable".to_owned(), |variable| format!("`{variable}`"));
    let mut functions = program.functions.iter();
    let function = functions.find(|found| Some(found.id) == problem.function);
    let function = function.map(|function| format!("`{}`", short(&function.name)));
    let passed = function
        .as_ref()
        .map_or("this call passes".to_owned(), |function| {
            format!("{function} gets here")
        });
    let function = function.unwrap_or_else(|| "what is called".to_owned());
    let (message, label) = if problem.under == problem.at {
        (
            format!(
                "{function} runs the function that it gets in several tasks at once, so it cannot \
                 be passed as a value: two tasks could then change the same variable without an \
                 error"
            ),
            "",
        )
    } else if problem.in_clause == problem.at {
        (
            format!(
                "this code uses {variable}, and so does a clause of the `handle` around it; with \
                 tasks, both could run at the same time"
            ),
            "this `handle`",
        )
    } else if problem.in_clause == problem.under {
        (
            format!(
                "this function uses {variable}, and {function} can run it in several tasks at the \
                 same time"
            ),
            "",
        )
    } else {
        (
            format!(
                "two functions that {passed} use {variable}, and they can run in two tasks at the \
                 same time"
            ),
            "the other function is here",
        )
    };
    let mut report = Report::new(SpecRule::EFF_33, place(problem.under)?, message);
    if problem.in_clause != problem.under
        && let Some(place) = place(problem.in_clause)
    {
        report = report.label(place, label);
    }
    if problem.under == problem.at {
        return Some(report.note(
            "write a closure that calls it, as in `fn() f(work)`, with the function that it should \
             run",
        ));
    }
    Some(report.note(
        "use the variable in only one of them, and read it after the call, when the tasks have \
         ended; to change it in several places, write an effect with an operation for that",
    ))
}

fn report(program: &Program, lowered: &LoweredAll, problem: &Unreachable) -> Option<Report> {
    let place = |expression| place(lowered, problem.code, expression);
    let effect = &problem.effect;
    let used = place(problem.used)?;
    let message = match problem.handler {
        HandlerOf::Handle(_) => format!(
            "a task cannot use `{effect}` here, because a clause of the `handle` for it has code \
             after `resume`"
        ),
        HandlerOf::Function(function) => {
            let mut functions = program.functions.iter();
            let function = functions.find(|found| found.id == function)?;
            format!(
                "a task cannot use `{effect}` here, because `{}`, which handles it, has code after \
                 `resume`",
                short(&function.name)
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
        "put the `handle` inside the function of the task, or make `resume(...)` the last call in \
         each clause and collect values in a `mut` variable",
    ))
}
