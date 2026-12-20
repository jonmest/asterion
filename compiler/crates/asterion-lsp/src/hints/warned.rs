//! The places of the warnings about values from outside, which replace the hints there (TYP-65).

use asterion_compile::Compilation;
use asterion_diag::{Diagnostic, Location};
use asterion_span::{FileId, TextRange};

/// The places in `file` of the warnings about values from outside (TYP-65).
pub(crate) fn of(compilation: &Compilation, file: FileId) -> Vec<TextRange> {
    let reports = compilation.diagnostics.iter().map(Diagnostic::report);
    let from_outside = reports.filter(|report| asterion_compile::is_from_outside(report));
    let spans = from_outside.filter_map(|report| match report.location() {
        Location::Text(span) => Some(span),
        Location::Node(anchor) => compilation.find(anchor),
    });
    let in_file = spans.filter(|span| span.file == file);
    in_file.map(|span| span.range).collect()
}

/// The place of the warning that contains `range`, if there is one.
pub(crate) fn covering(warned: &[TextRange], range: TextRange) -> Option<TextRange> {
    warned
        .iter()
        .find(|place| place.contains_range(range))
        .copied()
}
