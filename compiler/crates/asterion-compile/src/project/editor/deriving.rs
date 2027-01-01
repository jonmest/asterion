//! What the names after `deriving` stand for.

use asterion_span::{FileId, TextSize};

use crate::compilation::Compilation;
use crate::library::Library;
use crate::project::editor::candidate::{Candidate, CandidateKind};

impl Compilation {
    /// What can stand after `deriving` in `file` without an import: the traits and modules in scope.
    #[must_use]
    pub fn derivable(&self, library: &Library, file: FileId, offset: TextSize) -> Vec<Candidate> {
        let mut found = self.names(library, file, offset);
        let is_offered = |kind| matches!(kind, CandidateKind::Trait | CandidateKind::Module);
        found.retain(|candidate| is_offered(candidate.kind));
        found
    }
}
