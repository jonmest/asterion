//! What other packages can notice of a package, as text.

use asterion_resolve::PackageId;
use asterion_span::FileId;
use asterion_syntax::SyntaxNode;
use asterion_syntax::ast::{self, AstNode, SourceFile};

use crate::compilation::Compilation;

impl Compilation {
    /// Whether a file is a test file (MOD-03).
    #[must_use]
    pub fn is_test_file(&self, file: FileId) -> bool {
        let kept = self.index.kept.as_ref();
        kept.is_some_and(|kept| kept.modules.is_test_file(file))
    }

    /// The declarations of the package itself, and what its indexes pass on, without the code in
    /// them, comments, and tests. As long as this text stays the same, the packages that use this
    /// one have the same errors: the inside of a function never matters to others (PAT-02).
    #[must_use]
    pub fn seen_by_others(&self) -> String {
        let mut seen = String::new();
        let files = self.index.kept.iter().flat_map(|kept| &kept.files);
        let own = files.filter(|file| file.package == PackageId::PROGRAM);
        for file in own {
            seen.push_str(&file.module);
            seen.push_str(&declarations(file.syntax()));
        }
        seen
    }
}

/// The declarations of a file without the code in them, and what it passes on (MOD-33).
pub(crate) fn declarations(file: &SourceFile) -> String {
    let mut seen = String::new();
    for import in file.imports() {
        if import.visibility().is_some() {
            add_declaration(import.syntax(), &mut seen);
        }
    }
    for item in file.items() {
        if !matches!(item, ast::Item::Test(_)) {
            add_declaration(item.syntax(), &mut seen);
        }
    }
    seen
}

fn add_declaration(item: &SyntaxNode, seen: &mut String) {
    let functions = item.descendants().filter_map(ast::Fn::cast);
    let bodies = functions.filter_map(|function| function.body());
    let bodies: Vec<_> = bodies.map(|body| body.syntax().text_range()).collect();
    for token in asterion_syntax::descendant_tokens(item) {
        let is_inside = bodies
            .iter()
            .any(|body| body.contains_range(token.text_range()));
        if !is_inside && !token.kind().is_trivia() {
            seen.push(' ');
            seen.push_str(token.text());
        }
    }
}
