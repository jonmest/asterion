//! Turns source files into Core.
//!
//! [`compile`] runs all steps, from text to checked code. If there is no error, it then turns each
//! function and test into Core.

mod clashes;
mod code;
mod code_view;
mod compilation;
mod files;
mod library;
mod project;
mod start;
mod surface;
mod trust;
mod warnings;

pub use asterion_check::{Checked, Ty};
pub use asterion_core::{Beginning, Program, ReachedFrom, Ways};
pub use asterion_resolve::{Argument, BinaryOperator, Body, Expr, ExprId, Literal, Offer};
pub use asterion_resolve::{Layer, LayerForeign, PackageTarget, PackageTargets, similar};
pub use asterion_syntax;
pub use asterion_syntax::{is_keyword, is_word};
pub use code::text::packed::{PackedError, ReadPacked};
pub use code_view::Code;
pub use compilation::{
    Compilation, Unfinished, analyze, analyze_with, check_with, compile, compile_for_debugger,
    compile_packages, compile_with, compile_with_coverage, connections,
};
pub use files::connections::{Connection, MADE};
pub use files::module_path::{is_module_of_folder, module_of_path, root_of};
pub use files::{Dependency, Excerpt, Origin, Package, Source, Used};
pub use library::{Indexed, Library, LibraryChange, library, library_path};
pub use project::{
    Audience, Candidate, CandidateKind, Declared, Imported, Index, Inlay, InlayKind, NameKind,
    NewImport, Outline, OutlineKind, Referred, RenameProblem, Spot, Use,
};
pub use surface::{
    ApiChange, ApiChanges, Apis, Change, Number, ReadError, ReadProblem, Surface, VersionChange,
    number,
};
pub use trust::Audited;
pub use warnings::outside::is_from_outside;
