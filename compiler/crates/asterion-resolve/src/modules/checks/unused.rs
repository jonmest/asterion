//! Imports that nothing uses (ARC-21).

use asterion_diag::{Diagnostics, Edit, Fix, Location, Report};
use asterion_span::{FileId, ItemId, NodeId, Symbol, UnorderedSet};
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use crate::modules::item_tree::{Import, Item, ItemKind, ItemTree, Visibility};
use crate::modules::module_scope::ModuleScope;
use crate::modules::names::{Definition, Program};

/// Warns about imports whose names do not occur in the rest of the file. An import also counts as
/// used if a local variable has the same name, and a trait if one of its functions is called, as in
/// `Order.empty()` (EXP-40), so there can be a warning too few, but never one too many.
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
        // What an index passes on is for others (MOD-33), and an import that failed was reported
        // (MOD-31).
        if import.passes_on() || program.modules.find_from(from, &import.path).is_none() {
            continue;
        }
        if brings_implementations(import, from, program) {
            continue;
        }
        // Two imports of one module were reported, and become one.
        let mut same = tree
            .imports
            .iter()
            .filter(|other| other.is_same_module(import));
        if same.nth(1).is_some() {
            continue;
        }
        for (name, node) in unused(import, &used) {
            let has_failed = matches!(scope.find(name), Some(Definition::Error(_)));
            if has_failed || is_trait_in_use(import, name, (tree, program), &used) {
                continue;
            }
            let place = Location::node(tree.imports_id, node);
            let message = format!("`{}` is imported but not used", program.text(name));
            let title = format!("remove `{}` from the imports", program.text(name));
            let fix = Fix::new(title, Edit::DropImported(place));
            let fix = fix.for_all("remove all unused imports");
            diagnostics.warning(Report::new(SpecRule::ARC_21, place, message).fix(fix));
        }
    }
    diagnostics
}

/// Whether a whole module is imported that gives others nothing but implementations.
fn brings_implementations(import: &Import, from: FileId, program: &Program<'_>) -> bool {
    let found = program.modules.find_from(from, &import.path);
    let Some(file) = found.filter(|_| import.names.is_empty()) else {
        return false;
    };
    let items = &(program.trees)(file).items;
    let is_implementation = |item: &Item| matches!(item.kind, ItemKind::Impl);
    let is_for_others = |item: &Item| {
        let is_inside = matches!(item.kind, ItemKind::Impl | ItemKind::ImplFunction);
        !is_inside && item.visibility != Visibility::Private
    };
    items.iter().any(is_implementation) && !items.iter().any(is_for_others)
}

/// Whether the name is that of a trait, or of a module with one, whose functions the file calls by
/// their names alone.
fn is_trait_in_use(
    import: &Import,
    name: Symbol,
    from: (&ItemTree, &Program<'_>),
    used: &UnorderedSet<Symbol>,
) -> bool {
    let (tree, program) = from;
    let Some(file) = program
        .modules
        .find_from(tree.imports_id.file, &import.path)
    else {
        return false;
    };
    let start = if import.names.is_empty() {
        String::new()
    } else {
        format!("{}.", program.text(name))
    };
    // A name for several traits brings the functions of all of them (TYP-101).
    let given = program.given(file, name);
    let parts = given.and_then(|given| program.trait_names.parts(given.item.id));
    let mut parts = parts.into_iter().flatten().filter_map(|part| part.ok());
    let is_called = |part: ItemId| {
        let start = format!("{}.", program.text(part.name));
        let functions = (program.trees)(part.file).items.iter();
        let mut functions = functions.map(|item| program.text(item.id.name));
        functions.any(|function| {
            let function = function.strip_prefix(&start);
            function.is_some_and(|name| used.contains(&program.symbols.intern(name)))
        })
    };
    if parts.any(is_called) {
        return true;
    }
    program.all_given(file).iter().any(|given| {
        let whole = program.text(given.item.id.name);
        matches!(given.item.kind, ItemKind::TraitFunction { .. })
            && given.visibility != Visibility::Private
            && whole.starts_with(&start)
            && whole
                .rsplit_once('.')
                .is_some_and(|(_, function)| used.contains(&program.symbols.intern(function)))
    })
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
