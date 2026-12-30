//! What the names after `deriving` stand for.

use asterion_resolve::Names;
use asterion_span::{FileId, Span, TextSize};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::compilation::Compilation;
use crate::library::Library;
use crate::project::completion::Asked;
use crate::project::editor::candidate::{Candidate, CandidateKind, Found};
use crate::project::editor::names::Finder;
use crate::project::editor::tokens;

impl Compilation {
    /// What can stand after `deriving` in `file` without an import: the traits and modules in scope,
    /// and what the library has for it, such as `Codec` (TYP-39).
    #[must_use]
    pub fn derivable(&self, library: &Library, file: FileId, offset: TextSize) -> Vec<Candidate> {
        let mut found = Found {
            all: self.names(library, file, offset),
        };
        let is_offered = |kind| matches!(kind, CandidateKind::Trait | CandidateKind::Module);
        found.all.retain(|candidate| is_offered(candidate.kind));
        let Some(asked) = Asked::new(self, library, file) else {
            return found.all;
        };
        let find = |names: &Names<'_>| names.all_after_deriving();
        let items = asked.with_names(find);
        for item in items.unwrap_or_default() {
            if let Some(candidate) = asked.candidate(item, None, CandidateKind::Trait) {
                found.add(candidate);
            }
        }
        found.all
    }
}

impl Finder<'_, '_> {
    /// A trait after `deriving` that needs no import, such as `Encode`, or a name for several, such as
    /// `Codec` (TYP-39).
    pub(super) fn trait_after_deriving(
        &self,
        token: &SyntaxToken,
        name: &SyntaxNode,
    ) -> Option<Span> {
        let parent = name.parent()?;
        if parent.kind() != SyntaxKind::DerivedTrait {
            return None;
        }
        let find = |names: &Names<'_>| names.after_deriving(token.text());
        self.item_place(self.asked.with_names(find).flatten()?)
    }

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
