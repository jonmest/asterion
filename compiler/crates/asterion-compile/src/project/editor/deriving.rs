//! What the names after `deriving` stand for.

use asterion_span::{FileId, Span, TextSize};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::compilation::Compilation;
use crate::library::Library;
use crate::project::editor::candidate::{Candidate, CandidateKind};
use crate::project::editor::names::Finder;
use crate::project::editor::tokens;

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

impl Finder<'_, '_> {
    /// The function in `Decode(parse)`, or the operation in `Remote(list)`.
    pub(super) fn function_after_deriving(
        &self,
        token: &SyntaxToken,
        parent: &SyntaxNode,
    ) -> Option<Span> {
        let effect = parent
            .ancestors()
            .find(|node| node.kind() == SyntaxKind::Effect);
        if let Some(effect) = effect {
            let from = self.asked.from;
            return tokens::member_of(from, &effect, SyntaxKind::Fn, token.text());
        }
        self.scope_place(token)
    }
}
