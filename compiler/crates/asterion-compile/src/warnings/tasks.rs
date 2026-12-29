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
                "{function} calls the function that it gets for a task while another call of it runs, \
                 so it cannot be used as a value: nobody would see that the function shares a variable"
            ),
            "",
        )
    } else if problem.in_clause == problem.at {
        (
            format!(
                "this code and a clause of the `handle` around it can share {variable}; the code can \
                 run tasks, and the clause can run for one of them at the same time"
            ),
            "this `handle`",
        )
    } else if problem.in_clause == problem.under {
        (
            format!(
                "this function shares {variable}, and {function} can call it for a task while another \
                 call of it runs"
            ),
            "",
        )
    } else {
        (
            format!(
                "the functions that {passed} share {variable}, and one of them can run for a task while \
                 the other one runs"
            ),
            "the other function",
        )
    };
    let mut report = Report::new(SpecRule::EFF_33, place(problem.under)?, message);
    if problem.in_clause != problem.under
        && let Some(place) = place(problem.in_clause)
    {
        report = report.label(place, label);
    }
    if problem.under == problem.at {
        return Some(report.note("write a closure that calls it with the function that is meant"));
    }
    Some(report.note(
        "use the variable in one of them only, and look at it after the call, when the tasks have \
         ended; where several places have to change it, give an effect an operation for that",
    ))
}

fn report(program: &Program, lowered: &LoweredAll, problem: &Unreachable) -> Option<Report> {
    let place = |expression| place(lowered, problem.code, expression);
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
        "put the `handle` inside of the function of the task, or let each clause end with \
         `resume(...)` and keep what it collects in a `mut` variable",
    ))
}
