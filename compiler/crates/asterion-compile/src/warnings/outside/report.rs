//! The text of a warning about a value from outside (TYP-65).

use asterion_diag::{Location, Report};
use asterion_resolve::Program;
use asterion_spec::SpecRule;

use crate::warnings::outside::found::Warning;
use crate::warnings::outside::table::{Danger, Source};

/// The warning, at the operation, with the value as its second place.
pub(crate) fn report(warning: &Warning, program: Program<'_>) -> Report {
    let sink = &warning.sink;
    let name = |item: asterion_span::ItemId| program.symbols.text(item.name);
    let value = sink.name.map_or_else(
        || noun(sink.danger).to_owned(),
        |name| format!("`{}`", program.symbols.text(name)),
    );
    let can = can(sink.danger);
    let from = from(warning.source);
    let message = format!("{} here", whole(warning.source));
    let place = Location::node(sink.item, sink.node);
    let operand = Location::node(sink.item, sink.operand);
    let mut report = Report::new(SpecRule::TYP_65, place, message);
    report = match warning.through {
        None => report.label(operand, format!("{value} comes from {from} and {can}")),
        Some(through) => report
            .label(operand, format!("{value} {can}"))
            .note(format!(
                "it comes from {from} through the call of `{}` in `{}`",
                name(through.callee),
                name(through.caller)
            )),
    };
    if warning.is_compared {
        report = report.note("it is compared before this, but that does not rule this case out");
    }
    report.note(match &sink.safe {
        Some(safe) => format!("`{safe}` gives `None` instead"),
        None => first(sink.danger).to_owned(),
    })
}

/// How the program looks at the value first, where no other function does.
fn first(danger: Danger) -> &'static str {
    match danger {
        Danger::Position | Danger::End => "compare it with `len()` first",
        Danger::Empty => "check it with `is_empty()` first",
        Danger::Zero | Danger::Large | Danger::Low | Danger::High | Danger::Width | Danger::Fit => {
            "check that it is between two limits first, as in `if n > 0 && n < 100 { ... }`"
        }
    }
}

/// Whether a report is a warning about a value from outside, which the language server shows
/// instead of its hint at the same place.
#[must_use]
pub fn is_from_outside(report: &Report) -> bool {
    report.rule() == Some(SpecRule::TYP_65)
}

/// What the value does: a panic ends the program, but in a request usually only that (PRG-100).
fn whole(source: Source) -> &'static str {
    match source {
        Source::Request => "a request can cause a panic",
        Source::Argument => "a command-line argument can stop the program",
        Source::Variable => "an environment variable can stop the program",
        Source::File => "the content of a file can stop the program",
        Source::Network => "data from the network can stop the program",
        Source::Input => "the standard input can stop the program",
        Source::Answer => "the answer of another server can stop the program",
    }
}

/// Where the value comes from.
fn from(source: Source) -> &'static str {
    match source {
        Source::Request => "the request",
        Source::Argument => "a command-line argument",
        Source::Variable => "an environment variable",
        Source::File => "a file",
        Source::Network => "the network",
        Source::Input => "the standard input",
        Source::Answer => "the answer of another server",
    }
}

/// What the value can be that stops the program.
fn can(danger: Danger) -> &'static str {
    match danger {
        Danger::Zero => "can be 0",
        Danger::Position | Danger::End => "can be outside the array",
        Danger::Empty => "can be empty",
        Danger::Large => "can be so large that the text would be too long for the memory",
        Danger::Low => "can be larger than `high`",
        Danger::High => "can be smaller than `low`",
        Danger::Width => "can be as large as the number of bits of the type",
        Danger::Fit => "can be too large or too small for the other type",
    }
}

/// What the value is, when it has no name.
fn noun(danger: Danger) -> &'static str {
    match danger {
        Danger::Empty => "this text",
        Danger::Zero
        | Danger::Position
        | Danger::End
        | Danger::Large
        | Danger::Low
        | Danger::High
        | Danger::Width
        | Danger::Fit => "this number",
    }
}
