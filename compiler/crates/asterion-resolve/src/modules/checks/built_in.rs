//! The types that the library declares because they are built into the language.

use asterion_diag::{Location, Report};
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::modules::names::{BuiltIn, Program};

/// What is wrong with a type in an `extern` block, if anything is.
// [TYP-105]
pub(crate) fn problem(
    program: &Program<'_>,
    item: ItemId,
    built_in: Option<BuiltIn>,
    place: Location,
) -> Option<Report> {
    let message = if !program.modules.is_in_library(item.file) {
        "only the standard library declares types in an `extern` block: those that are built into the \
         language"
            .to_owned()
    } else if built_in.is_none() {
        format!(
            "the language has no built-in type `{}`",
            program.text(item.name)
        )
    } else {
        return None;
    };
    Some(Report::new(SpecRule::TYP_105, place, message))
}
