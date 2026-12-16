//! Diagnostics as data. How they look is decided by `asterion-render` and the language server.

mod report;
mod sink;

pub use report::{Edit, Hint, Label, Location, Report};
pub use sink::{Diagnostic, Diagnostics, ErrorReported, Severity};

/// Reports a broken assumption inside the compiler and returns [`ErrorReported`], so that the
/// caller can continue with a poison value instead of crashing (STD-03).
///
/// ```
/// use asterion_diag::{Diagnostics, Location, ice};
///
/// fn lower(diagnostics: &mut Diagnostics, place: Location, arity: usize) {
///     let _poison = ice!(diagnostics, place, "constructor with {arity} fields has no type");
/// }
/// ```
#[macro_export]
macro_rules! ice {
    ($diagnostics:expr, $location:expr, $($message:tt)+) => {
        $diagnostics.internal_error($location, &::std::format!($($message)+))
    };
}
