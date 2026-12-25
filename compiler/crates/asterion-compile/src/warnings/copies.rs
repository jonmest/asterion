//! Changes of arrays in loops and clauses that copy the whole array (EXP-07).

use asterion_core::{Around, Expr, ExprId, Function, Holds, InPlace, Reason, Refusal, Repeat};
use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::PackageId;
use asterion_span::{FileId, ItemId, NodeId, UnorderedMap};
use asterion_spec::SpecRule;

use crate::code::lowering::Places;
use crate::project::Project;

/// A warning for each change in a loop or clause that copies an array that grows. Code of other
/// packages and of test files gets none, and neither do tests, which the pass does not report.
pub(crate) fn warnings(
    project: &Project<'_>,
    changed: &InPlace,
    places: &UnorderedMap<ItemId, Places>,
    is_test_file: &dyn Fn(FileId) -> bool,
) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    for refusal in &changed.refusals {
        let item = refusal.function;
        let is_program = project.file(item.file).package == PackageId::PROGRAM;
        let Some(around) = refusal.around.filter(|around| around.grows) else {
            continue;
        };
        let functions = &changed.program.functions;
        let function = functions.iter().find(|found| found.id == item);
        // The state of a `fold` is a variable of the library, which nobody can move or give another type.
        if function.is_some_and(|it| it.body.variables[refusal.variable].holds == Holds::State) {
            continue;
        }
        // Without a reason, the warning could not say what to do.
        if refusal.reason == Reason::Other || !is_program || is_test_file(item.file) {
            continue;
        }
        if let (Some(function), Some(places)) = (function, places.get(&item))
            && let Some(report) = report(functions, function, places, refusal, around)
        {
            diagnostics.warning(report);
        }
    }
    diagnostics
}

fn report(
    functions: &[Function],
    function: &Function,
    places: &Places,
    refusal: &Refusal,
    around: Around,
) -> Option<Report> {
    let item = function.id;
    let at = |expr: ExprId| -> Option<Location> {
        let node: NodeId = *places.get(&expr)?;
        Some(Location::node(item, node))
    };
    // An assignment that the pass moved into a branch has no place, but its value has.
    let assign = || {
        let Expr::Assign { value, .. } = function.body.expressions[refusal.assign] else {
            return None;
        };
        at(value)
    };
    let changed = at(refusal.assign).or_else(assign)?;
    let array = &function.body.variables[refusal.variable].name;
    let name = |variable| format!("`{}`", function.body.variables[variable].name);
    let what = match refusal.around?.repeat {
        Repeat::Loop => "each step of this loop copies",
        Repeat::Clause => "each run of this clause copies",
    };
    let called = |id| {
        let mut functions = functions.iter();
        let found = functions.find(|function| function.id == id);
        found.map_or_else(String::new, |function| function.name.clone())
    };
    let cause = cause(refusal.reason, array, &name, &called);
    let message = format!("{what} `{array}`, because {}", cause.because);
    let mut report = Report::new(SpecRule::EXP_07, changed, message);
    if let Reason::GivenAway(read) = refusal.reason
        && let Some(place) = at(read)
    {
        report = report.label(place, "the array is given away here");
    }
    if let Some(place) = at(around.expr) {
        let repeats = match around.repeat {
            Repeat::Loop => "the loop",
            Repeat::Clause => "the clause",
        };
        report = report.label(place, format!("{repeats} repeats the change"));
    }
    Some(report.note(cause.fix))
}

/// Why the change copies, and what to do about it.
struct Cause {
    because: String,
    fix: &'static str,
}

fn cause(
    reason: Reason,
    array: &str,
    name: &dyn Fn(asterion_core::VariableId) -> String,
    called: &dyn Fn(ItemId) -> String,
) -> Cause {
    let (because, fix) = match reason {
        Reason::Untracked => (
            format!("the compiler cannot see every read and change of `{array}`"),
            "keep the array in a `let mut` variable of its own, and change only that",
        ),
        Reason::InVariant => (
            "the array is inside a variant".to_owned(),
            "keep the array in its own `mut` variable, or use a `List`",
        ),
        Reason::TooDeep => (
            "the array is more than one level inside records and arrays".to_owned(),
            "keep the array in its own `mut` variable, and put it back when it is done",
        ),
        Reason::PositionChanges(position) => (
            format!("the position {} is a `mut` variable", name(position)),
            "keep the position in a `let` before the change",
        ),
        Reason::PositionComputed => (
            "the position is calculated in the change".to_owned(),
            "calculate the position with `let` before the change",
        ),
        Reason::TwoPositions => (
            "the new record is made from an element at another position".to_owned(),
            "change the element at the position that it was read from",
        ),
        Reason::CallBetween => (
            format!("the new value comes from code that can change `{array}`"),
            "compute the value first with `let`, then change the array",
        ),
        Reason::Chained => (
            "the change is made to the result of another change".to_owned(),
            "make one change at a time",
        ),
        Reason::FailsAfter => (
            "another field of the new record is calculated after the change, and could fail"
                .to_owned(),
            "calculate the other fields with `let` before the change",
        ),
        Reason::GivenAway(_) => (
            "the array is given away in each round, so the next change has to copy it".to_owned(),
            "give the array away after the loop, or keep a `List`",
        ),
        Reason::InFunction(function) => (
            format!(
                "`{}` makes the change, and cannot know that nobody else needs the old one",
                called(function)
            ),
            "change the array in the loop itself, or keep a `List` or a `Map`",
        ),
        Reason::Other => (
            "the compiler cannot show that nothing else holds the array".to_owned(),
            "keep the array in its own `mut` variable, or use a `List`",
        ),
    };
    Cause { because, fix }
}
