//! Names that people may write for a declaration because another language calls it so (MOD-32).

use asterion_diag::Report;
use asterion_span::{FileId, Symbol, SymbolTable};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxNode, SyntaxToken};

use crate::modules::elsewhere::{Advice, Missing};
use crate::modules::item_tree::Item;
use crate::modules::names::Program;
use crate::modules::suggest::{self, Listing};
use crate::source_map::{Declaration, Parent};

/// Whether the names of variants and operations count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Parts {
    Included,
    LeftOut,
}

/// Another name for a declaration, a variant, or an operation, from the line `/// also: drop` of
/// its comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherName {
    /// The other name, such as `drop`.
    pub other: String,
    /// The real one, such as `skip`.
    pub name: Symbol,
    /// The type of the variant, or the effect of the operation.
    pub owner: Option<Symbol>,
}

/// The other names of all declarations of a file.
pub(crate) fn all(declarations: &[Declaration], symbols: &SymbolTable) -> Vec<OtherName> {
    let mut found = Vec::new();
    for declaration in declarations {
        // The code of a derived declaration is that of its type.
        if matches!(declaration.parent, Parent::Derived(_) | Parent::Impl(..)) {
            continue;
        }
        let name = declaration.id.name;
        found.extend(of_node(declaration.syntax.syntax(), name, None));
        let parts = parts(&declaration.syntax).into_iter();
        let parts = parts.filter_map(|(part, node)| Some((symbols.intern(part?.text()), node)));
        found.extend(parts.flat_map(|(part, node)| of_node(&node, part, Some(name))));
    }
    found
}

fn of_node(node: &SyntaxNode, name: Symbol, owner: Option<Symbol>) -> Vec<OtherName> {
    let others = asterion_syntax::other_names(node).into_iter();
    let others = others.map(|other| OtherName { other, name, owner });
    others.collect()
}

/// The variants of a type, or the operations of an effect, with their names.
fn parts(item: &ast::Item) -> Vec<(Option<SyntaxToken>, SyntaxNode)> {
    match item {
        ast::Item::TypeDecl(declared) => {
            let variants = declared.variants();
            let variants = variants.map(|part| (part.name(), part.syntax().clone()));
            variants.collect()
        }
        ast::Item::Effect(effect) => {
            let members = effect.members().into_iter();
            let functions = members.flat_map(|list| list.functions());
            let functions = functions.map(|part| (part.name(), part.syntax().clone()));
            functions.collect()
        }
        ast::Item::Fn(_)
        | ast::Item::BuiltInType(_)
        | ast::Item::Extern(_)
        | ast::Item::Const(_)
        | ast::Item::Trait(_)
        | ast::Item::Impl(_)
        | ast::Item::Test(_) => Vec::new(),
    }
}

impl<'program> Program<'program> {
    /// The real names of what code in the file `from` may mean by `written` in the module `file`,
    /// each with the type or effect that it belongs to.
    #[must_use]
    pub fn known_as(&self, file: FileId, written: &str, from: FileId) -> Vec<&'program OtherName> {
        let snake = snake_case(written);
        let mut found = Vec::new();
        let given = self.all_given(file);
        let given = given
            .iter()
            .filter(|given| given.is_for(from, self.modules));
        for given in given {
            let name = given.item.id.name;
            let others = (self.trees)(given.item.id.file).other_names.iter();
            let others = others.filter(|other| other.owner.unwrap_or(other.name) == name);
            found.extend(others.filter(|other| other.other == written || other.other == snake));
        }
        found
    }
}

/// Says what a declaration of the module `file` is called that code in the file `from` may mean by
/// `written`.
pub(crate) fn called_in(
    file: FileId,
    written: &str,
    program: &Program<'_>,
    from: FileId,
) -> Option<Advice> {
    let mut others = program.known_as(file, written, from);
    if others.is_empty() {
        // Functions that are called by the dot stay in the parts of an index (MOD-40).
        let parts = program.modules.parts_of(file);
        others = parts
            .flat_map(|part| program.known_as(part, written, from))
            .collect();
    }
    let names = others.iter().map(|other| other.real(program.symbols));
    let names: Vec<_> = names.collect();
    Some(Advice::Names {
        note: called(written, &names)?,
        written: written.to_owned(),
        names,
    })
}

/// The names that code in the file `from` can use of the module `file`.
pub(crate) fn names_of(file: FileId, program: &Program<'_>, from: FileId) -> Vec<String> {
    let given = program.all_given(file).into_iter();
    let visible =
        given.filter(|given| given.item.has_own_name() && given.is_for(from, program.modules));
    visible
        .map(|given| program.text(given.item.id.name))
        .collect()
}

/// A name such as `forEach` in the form that names have here: `for_each`.
#[must_use]
pub fn snake_case(name: &str) -> String {
    let mut snake = String::new();
    for letter in name.chars() {
        if letter.is_ascii_uppercase()
            && snake.ends_with(|before: char| before.is_ascii_lowercase())
        {
            snake.push('_');
        }
        snake.push(letter.to_ascii_lowercase());
    }
    snake
}

impl OtherName {
    /// The real name as code writes it, such as `Files.remove` for an operation.
    pub(crate) fn real(&self, symbols: &SymbolTable) -> String {
        let name = symbols.text(self.name);
        // Every module knows the variants of `Option` and `Result`, which need no type.
        let is_known = |owner: &str| owner == "Option" || owner == "Result";
        match self.owner.map(|owner| symbols.text(owner)) {
            Some(owner) if !is_known(&owner) => format!("{owner}.{name}"),
            Some(_) | None => name,
        }
    }
}

impl Missing<'_> {
    /// Says what every module knows and has this as its other name (MOD-32).
    pub(crate) fn other_name_of_known(&self, parts: Parts) -> Option<Advice> {
        let name = self.program.text(self.name);
        let known = self.known_by_other_name(&name, parts);
        let note = called(&name, &known)?;
        Some(Advice::Names {
            note,
            written: name,
            names: known,
        })
    }

    /// What every module knows and people may call `written`.
    fn known_by_other_name(&self, written: &str, parts: Parts) -> Vec<String> {
        let modules = self.program.modules;
        let Some(prelude) = modules.prelude() else {
            return Vec::new();
        };
        let tree = (self.program.trees)(prelude);
        let symbols = self.program.symbols;
        let known = self
            .program
            .known_as(prelude, written, self.from)
            .into_iter();
        let known = known.filter(|other| parts == Parts::Included || other.owner.is_none());
        let mut known: Vec<_> = known.map(|other| other.real(symbols)).collect();
        for import in &tree.imports {
            let Some(file) = modules.find(&import.path) else {
                continue;
            };
            let passed_on = |name| import.names.iter().any(|imported| imported.name == name);
            // The prelude gives it to every module, whoever else can import it.
            let others = self.program.known_as(file, written, prelude).into_iter();
            let others = others.filter(|other| other.owner.is_none() && passed_on(other.name));
            let names = others.map(|other| self.program.text(other.name));
            for other in names {
                if !known.contains(&other) {
                    known.push(other);
                }
            }
        }
        known
    }
}

/// Adds the variant of the type `item` that code in the file `from` may mean by `written`.
#[must_use]
pub fn with_variant(
    report: Report,
    written: &str,
    item: &Item,
    program: &Program<'_>,
    from: FileId,
) -> Report {
    let module = program.modules.place_of(item.id);
    let others = program.known_as(module, written, from).into_iter();
    let others = others.filter(|other| other.owner == Some(item.id.name));
    let others: Vec<_> = others.map(|other| program.text(other.name)).collect();
    if let Some(called) = called(written, &others) {
        return suggest::with_names(report.note(called), written, &others);
    }
    let names = item.variants(from).iter().map(|name| program.text(*name));
    suggest::nearest(report, written, &names.collect::<Vec<_>>(), Listing::Few)
}

/// Says what `written` is called here, if one of these is it.
#[must_use]
pub fn called(written: &str, names: &[String]) -> Option<String> {
    let names = (!names.is_empty()).then(|| suggest::either(names))?;
    Some(format!("`{written}` is called {names} here"))
}
