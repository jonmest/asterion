//! Imports that nothing uses (ARC-21).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_span::{Anchor, NodeId, Symbol, UnorderedSet};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxElement, SyntaxKind};

use crate::item_tree::{Import, ItemKind, ItemTree, TypeShape};
use crate::names::Program;

/// Warns about imports whose names do not occur in the rest of the file. An import also counts as
/// used if a local variable has the same name, so there can be a warning too few, but never one
/// too many.
pub fn unused_imports(
    source: &ast::SourceFile,
    tree: &ItemTree,
    program: &Program<'_>,
) -> Diagnostics {
    let tokens = source
        .items()
        .flat_map(|item| item.syntax().descendants_with_tokens())
        .filter_map(SyntaxElement::into_token)
        .filter(|token| {
            matches!(
                token.kind(),
                SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
            )
        });
    let mut used = UnorderedSet::default();
    for token in tokens {
        used.insert(program.symbols.intern(token.text()));
    }
    let mut diagnostics = Diagnostics::default();
    for import in &tree.imports {
        for (name, node) in unused(import, &used, program) {
            let place = Location::Node(Anchor {
                item: tree.imports_id,
                node,
            });
            let message = format!("`{}` is imported but not used", program.text(name));
            diagnostics.warning(Report::new(SpecRule::ARC_21, place, message));
        }
    }
    diagnostics
}

fn unused(
    import: &Import,
    used: &UnorderedSet<Symbol>,
    program: &Program<'_>,
) -> Vec<(Symbol, NodeId)> {
    let Some(binding) = import.binding else {
        return Vec::new();
    };
    if import.names.is_empty() {
        let is_used = used.contains(&binding);
        return if is_used {
            Vec::new()
        } else {
            vec![(binding, import.node)]
        };
    }
    let module = program.modules.find(&import.path);
    let names = import.names.iter().filter(|imported| {
        let item = module.and_then(|file| (program.trees)(file).named(imported.name));
        let variants = match item.map(|item| &item.kind) {
            Some(ItemKind::Type(TypeShape::Sum(variants), _)) => variants.as_slice(),
            _ => &[],
        };
        let mut reasons = variants.iter().chain(std::iter::once(&imported.name));
        !reasons.any(|name| used.contains(name))
    });
    names
        .map(|imported| (imported.name, imported.node))
        .collect()
}
