//! Imports that nothing uses (ARC-21).

use asterion_diag::{Diagnostics, Location, Report};
use asterion_span::{NodeId, Symbol, UnorderedSet};
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use crate::modules::item_tree::{Import, ItemTree};
use crate::modules::module_scope::ModuleScope;
use crate::modules::names::{Definition, Program};

/// Warns about imports whose names do not occur in the rest of the file. An import also counts as
/// used if a local variable has the same name, so there can be a warning too few, but never one
/// too many.
#[must_use]
pub fn unused_imports(
    source: &ast::SourceFile,
    tree: &ItemTree,
    scope: &ModuleScope,
    program: &Program<'_>,
) -> Diagnostics {
    let tokens = source
        .items()
        .flat_map(|item| asterion_syntax::descendant_tokens(item.syntax()))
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
    let from = tree.imports_id.file;
    for import in &tree.imports {
        // An import that failed was reported (MOD-31).
        if program.modules.find_from(from, &import.path).is_none() {
            continue;
        }
        for (name, node) in unused(import, &used) {
            if let Some(Definition::Error(_)) = scope.find(name) {
                continue;
            }
            let place = Location::node(tree.imports_id, node);
            let message = format!("`{}` is imported but not used", program.text(name));
            diagnostics.warning(Report::new(SpecRule::ARC_21, place, message));
        }
    }
    diagnostics
}

fn unused(import: &Import, used: &UnorderedSet<Symbol>) -> Vec<(Symbol, NodeId)> {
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
    let names = import.names.iter();
    names
        .filter(|imported| !used.contains(&imported.name))
        .map(|imported| (imported.name, imported.node))
        .collect()
}
