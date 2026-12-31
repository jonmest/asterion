//! Changes of arrays in loops and clauses that copy the whole array (EXP-07).
//!
//! A native program changes more of them in place than JavaScript, so what is said depends on the targets of the module
//! (PKG-03). Where nobody says them, as for a single file that is only checked, the program is a native one.

use asterion_core::{Expr, ExprId, Function, Holds, InPlace, Natively, Reason, Refusal, Repeat};
use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Modules, PackageTarget};
use asterion_span::{ItemId, NodeId, UnorderedMap};
use asterion_spec::SpecRule;

use crate::code::lowering::Places;
use crate::project::Project;

/// A warning for each change in a loop or clause that copies an array that grows. Code of other
/// packages and of test files gets none, and neither do tests, which the pass does not report.
pub(crate) fn warnings(
    project: &Project<'_>,
    changed: &InPlace,
    places: &UnorderedMap<ItemId, Places>,
    modules: &Modules,
) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    for refusal in &changed.refusals {
        let item = refusal.function;
        let is_looked_at = project.file(item.file).package == project.looked_at.package();
        let functions = &changed.program.functions;
        let function = functions.iter().find(|found| found.id == item);
        if function.is_some_and(|it| is_state(it, refusal)) {
            continue;
        }
        // Without a reason, the warning could not say what to do.
        if !refusal.is_worth_saying() || !is_looked_at || modules.is_test_file(item.file) {
            continue;
        }
        let Some(copied) = copied_in(refusal, modules.targets_with(item.file)) else {
            continue;
        };
        if let (Some(function), Some(places)) = (function, places.get(&item))
            && let Some(report) = report(functions, function, places, refusal, copied)
        {
            diagnostics.warning(report);
        }
    }
    diagnostics
}

/// The programs in which a change copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Where {
    /// All that the module is for.
    Everywhere,
    /// Only pages, and the module is also for native programs.
    InPages,
}

/// Where a change copies, in a module with these targets. `None` if it does nowhere.
fn copied_in(refusal: &Refusal, targets: Option<Vec<PackageTarget>>) -> Option<Where> {
    let targets = targets.unwrap_or_else(|| vec![PackageTarget::Native]);
    if refusal.natively == Natively::Copies {
        return Some(Where::Everywhere);
    }
    if !targets.contains(&PackageTarget::Browser) {
        return None;
    }
    if targets.contains(&PackageTarget::Native) {
        Some(Where::InPages)
    } else {
        Some(Where::Everywhere)
    }
}

fn report(
    functions: &[Function],
    function: &Function,
    places: &Places,
    refusal: &Refusal,
    copied: Where,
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
    let what = match refusal.around.map(|around| around.repeat) {
        Some(Repeat::Loop) => "each step of this loop copies",
        Some(Repeat::Clause) => "each run of this clause copies",
        None => "each call of this function copies",
    };
    let called = |id| {
        let mut functions = functions.iter();
        let found = functions.find(|function| function.id == id);
        found.map_or_else(String::new, |function| function.name.clone())
    };
    let cause = cause(refusal.reason, function, array, &name, &called);
    let pages = match copied {
        Where::Everywhere => "",
        Where::InPages => "in the browser, ",
    };
    let message = format!("{pages}{what} `{array}`, because {}", cause.because);
    let mut report = Report::new(SpecRule::EXP_07, changed, message);
    if let Reason::GivenAway(read) = refusal.reason
        && let Some(place) = at(read)
    {
        report = report.label(place, "the array is given away here");
    }
    if let Reason::CallsItself(call) = refusal.reason
        && let Some(place) = at(call)
    {
        report = report.label(place, format!("`{}` calls itself here", function.name));
    }
    if let Some(around) = refusal.around
        && let Some(place) = at(around.expr)
    {
        let repeats = match around.repeat {
            Repeat::Loop => "the loop",
            Repeat::Clause => "the clause",
        };
        report = report.label(place, format!("{repeats} repeats the change"));
    }
    Some(report.note(cause.fix))
}

/// The state of a `fold` is a variable of the library, which nobody can move or give another type.
fn is_state(function: &Function, refusal: &Refusal) -> bool {
    let holds = function.body.variables[refusal.variable].holds;
    refusal.around.is_some() && holds == Holds::State
}

/// What to do in a function that calls itself: a closure that changes the variable of who calls it makes the change
/// in place.
const WITH_A_CLOSURE: &str = "give the function a closure in place of the array, such as `fn(item) { all = all.push(item) }`, and keep \
     `let mut all` where the first call is";

/// Why the change copies, and what to do about it.
struct Cause {
    because: String,
    fix: &'static str,
}

fn cause(
    reason: Reason,
    around: &Function,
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
            format!("the position {} can change during the step", name(position)),
            "keep the position in a `let` before the change",
        ),
        Reason::PositionComputed => (
            "the position is calculated in the change".to_owned(),
            "calculate the position with `let` before the change",
        ),
        Reason::TwoPositions => (
            "the new element is made from one at another position".to_owned(),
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
        Reason::InFunction(function) => return in_function(function, around, called),
        Reason::CallsItself(_) => return calls_itself(&around.name),
        Reason::Other => (
            "the compiler cannot show that nothing else holds the array".to_owned(),
            "keep the array in its own `mut` variable, or use a `List`",
        ),
    };
    Cause { because, fix }
}

/// A change that a function makes, which can be the one that the loop is in.
fn in_function(function: ItemId, around: &Function, called: &dyn Fn(ItemId) -> String) -> Cause {
    let name = called(function);
    Cause {
        because: format!(
            "`{name}` makes the change, and cannot know that nobody else needs the old one"
        ),
        fix: if function == around.id {
            WITH_A_CLOSURE
        } else {
            "change the array in the loop itself, or keep a `List` or a `Map`"
        },
    }
}

fn calls_itself(name: &str) -> Cause {
    Cause {
        because: format!(
            "`{name}` calls itself with the changed array, and cannot know that nobody else needs the old one"
        ),
        fix: WITH_A_CLOSURE,
    }
}
