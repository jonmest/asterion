//! Collecting diagnostics.

use std::fmt;
use std::panic;

use crate::{Location, Report};

/// How serious a diagnostic is (ARC-21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// The specification forbids it. There is no output.
    Error,
    /// Valid, but probably wrong.
    Warning,
    /// A bug in the compiler. There is no output.
    InternalError,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::InternalError => "internal compiler error",
        })
    }
}

/// Proof that an error was reported. Poison values can only be made with one, so a program that
/// contains poison never compiles without an error message (PAT-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ErrorReported(());

/// A report that was emitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    severity: Severity,
    report: Report,
}

impl Diagnostic {
    /// How serious it is.
    #[must_use]
    pub fn severity(&self) -> Severity {
        self.severity
    }

    /// What it says.
    #[must_use]
    pub fn report(&self) -> &Report {
        &self.report
    }
}

/// The diagnostics of one compiler pass, in the order in which they were emitted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diagnostics {
    emitted: Vec<Diagnostic>,
}

impl Diagnostics {
    /// Emits an error.
    pub fn error(&mut self, report: Report) -> ErrorReported {
        self.emit(Severity::Error, report);
        ErrorReported(())
    }

    /// Emits a warning.
    pub fn warning(&mut self, report: Report) {
        self.emit(Severity::Warning, report);
    }

    /// Emits an error about the compiler itself. Use [`ice!`](crate::ice), which formats the
    /// message.
    #[track_caller]
    pub fn internal_error(&mut self, location: Location, message: &str) -> ErrorReported {
        let source = panic::Location::caller();
        let report = Report::about_compiler(location, message.to_owned())
            .note("This is a bug in Asterion, not in your program. Please report it.")
            .note(format!("Found in {}:{}", source.file(), source.line()));
        self.emit(Severity::InternalError, report);
        ErrorReported(())
    }

    /// Adds everything that `other` collected.
    pub fn append(&mut self, mut other: Self) {
        self.emitted.append(&mut other.emitted);
    }

    /// Takes out what `keep` refuses, because another report says it better. There has to be one:
    /// an [`ErrorReported`] may exist for what is taken out.
    pub fn retain(&mut self, mut keep: impl FnMut(&Report) -> bool) {
        self.emitted.retain(|diagnostic| keep(&diagnostic.report));
    }

    /// Whether nothing has been emitted yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.emitted.is_empty()
    }

    /// Whether any error or internal compiler error was emitted.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.emitted
            .iter()
            .any(|diagnostic| diagnostic.severity != Severity::Warning)
    }

    /// Everything emitted so far.
    pub fn iter(&self) -> impl Iterator<Item = &Diagnostic> {
        self.emitted.iter()
    }

    fn emit(&mut self, severity: Severity, report: Report) {
        self.emitted.push(Diagnostic { severity, report });
    }
}

#[cfg(test)]
mod tests {
    use asterion_span::{SourceFiles, Span, TextRange};
    use asterion_spec::SpecRule;

    use super::{Diagnostics, Severity};
    use crate::{Location, Report, ice};

    fn somewhere() -> Location {
        Location::Text(Span {
            file: SourceFiles::default().add("main.ast", ""),
            range: TextRange::default(),
        })
    }

    // [ARC-04]
    #[test]
    fn diagnostics_keep_their_order_and_rule() {
        let mut diagnostics = Diagnostics::default();
        diagnostics.warning(Report::new(SpecRule::EXP_15, somewhere(), "never reached"));
        diagnostics.error(Report::new(SpecRule::MODE_41, somewhere(), "already used"));
        let emitted: Vec<_> = diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.severity(), diagnostic.report().rule()))
            .collect();
        assert_eq!(
            emitted,
            [
                (Severity::Warning, Some(SpecRule::EXP_15)),
                (Severity::Error, Some(SpecRule::MODE_41)),
            ]
        );
    }

    #[test]
    fn internal_errors_name_the_compiler_source() {
        let mut diagnostics = Diagnostics::default();
        let _proof = ice!(diagnostics, somewhere(), "missing type for {}", "x");
        let diagnostic = diagnostics.iter().next().unwrap();
        assert_eq!(diagnostic.severity(), Severity::InternalError);
        assert_eq!(diagnostic.report().message(), "missing type for x");
        assert!(
            diagnostic
                .report()
                .notes()
                .iter()
                .any(|note| note.contains("sink.rs"))
        );
    }

    #[test]
    fn empty_and_error_checks_distinguish_warnings_from_errors() {
        let mut diagnostics = Diagnostics::default();
        assert!(diagnostics.is_empty());
        assert!(!diagnostics.has_errors());
        diagnostics.warning(Report::new(SpecRule::EXP_15, somewhere(), "never reached"));
        assert!(!diagnostics.is_empty());
        assert!(!diagnostics.has_errors());
        diagnostics.error(Report::new(SpecRule::MODE_41, somewhere(), "already used"));
        assert!(diagnostics.has_errors());
    }
}
