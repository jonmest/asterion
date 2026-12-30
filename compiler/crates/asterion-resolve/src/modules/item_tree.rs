//! What a file imports and declares, without the content of functions (PAT-02).

use std::iter;

use asterion_span::{FileId, ItemId, NodeId, Symbol, SymbolTable, UnorderedMap};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxElement, SyntaxKind, SyntaxToken};

use crate::code::literals;
use crate::derive::signature::DerivedFunction;
use crate::modules::checks::imports;
use crate::modules::names::BuiltIn;
use crate::modules::other_names::{self, OtherName};
use crate::source_map;
use crate::source_map::{Declaration, Numbers, Parent};

/// The imports and declarations of a file. Edits inside functions do not change it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemTree {
    /// The item that contains the nodes of the imports.
    pub imports_id: ItemId,
    /// The imports, in the order of the text.
    pub imports: Vec<Import>,
    /// The declarations, in the order of the text.
    pub items: Vec<Item>,
    /// What people may call them instead, in the order of the text (MOD-32).
    pub other_names: Vec<OtherName>,
    /// Where each declaration is in `items`.
    positions: Positions,
}

/// The positions of the declarations, by their identity and by their name. A name can be there twice
/// by mistake, and the first one counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Positions {
    by_id: UnorderedMap<ItemId, usize>,
    by_name: UnorderedMap<Symbol, usize>,
}

impl Positions {
    fn of(items: &[Item]) -> Self {
        let mut positions = Self::default();
        for (position, item) in items.iter().enumerate().rev() {
            positions.by_id.insert(item.id, position);
            positions.by_name.insert(item.id.name, position);
        }
        positions
    }
}

/// `import domain/order (Order)`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// Who can import its names from this module (MOD-33). Nobody can, without `pub`.
    pub visibility: Visibility,
    /// The path as it is written, such as `domain/order`.
    pub path: String,
    /// The name that stands for the module: the last part of its path, or the one after `as`. An
    /// import that passes on names gives the module none (MOD-33), so it only has one after `as`.
    pub binding: Option<Symbol>,
    /// The names that are imported on their own.
    pub names: Vec<ImportedName>,
    /// The import itself.
    pub node: NodeId,
}

impl Import {
    /// Whether another import is of the same module and gives it the same name. An import that
    /// passes on names stands beside one that does not, and beside others like it.
    pub(crate) fn is_same_module(&self, other: &Self) -> bool {
        let is_same = self.path == other.path && self.binding == other.binding;
        is_same && !self.passes_on() && !other.passes_on()
    }

    /// Whether its names are passed on to others (MOD-33).
    #[must_use]
    pub fn passes_on(&self) -> bool {
        self.visibility != Visibility::Private
    }
}

/// A name in the parentheses of an import.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportedName {
    /// The name.
    pub name: Symbol,
    /// Its place.
    pub node: NodeId,
}

/// A declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its identity.
    pub id: ItemId,
    /// Who can use it.
    pub visibility: Visibility,
    /// What it declares.
    pub kind: ItemKind,
    /// The place of its name.
    pub name: NodeId,
    /// Which function it is, if the compiler writes it because of `deriving` (TYP-24). The
    /// implementation around it counts as the first one.
    pub(crate) derived: Option<DerivedFunction>,
    /// The effect whose `deriving (Remote)` wrote it, if one did (PRG-20).
    pub written_for: Option<ItemId>,
}

/// Who can use a declaration (MOD-11). Sorted from few to many.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Visibility {
    /// Only its own module.
    Private,
    /// All modules of the package.
    Package,
    /// Everyone.
    Public,
}

/// What a declaration is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    /// `fn`
    Function,
    /// A function in an `extern` block, and where it comes from.
    ExternFunction(Foreign),
    /// A function in a `trait`.
    TraitFunction {
        /// Whether it is called on a value, as in `value.show()`.
        takes_self: bool,
    },
    /// A function in an `impl`.
    ImplFunction,
    /// A top-level `let`.
    Const,
    /// `type`
    Type(TypeShape, Abstraction),
    /// `type Array[T]` in an `extern` block: where the library declares a type that is built into the
    /// language. `None` if there is none with this name, which is reported (TYP-105).
    BuiltIn(Option<BuiltIn>),
    /// `trait`
    Trait,
    /// `trait Name = A + B`
    TraitAlias,
    /// `effect` with the names of its operations.
    Effect(Vec<Symbol>),
    /// `effect Name = { ... }`
    EffectAlias,
    /// `impl`
    Impl,
    /// `test`
    Test,
}

/// Where a function in an `extern` block comes from (FFI-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Foreign {
    /// The compiler has it. Only the standard library can use these.
    Intrinsic,
    /// `extern "js" from "./page.js"`, with the text after `from`.
    JavaScript(Option<String>),
    /// Another target.
    Other,
}

/// The sort of a type, with what is needed to find its constructors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeShape {
    /// `{ id: i32 }`
    Record,
    /// The names of the variants.
    Sum(Vec<Symbol>),
    /// Another type, also if it is wrapped by an `opaque` type.
    Other,
}

/// Whether other modules can see what a type consists of (MOD-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abstraction {
    /// They can.
    Transparent,
    /// They cannot.
    Opaque,
}

impl Import {
    /// The import as it is written, with `path` in place of its own path.
    pub(crate) fn written(&self, path: &str, symbols: &SymbolTable) -> String {
        let text = |path: &str| path.rsplit('/').next().map(|last| symbols.intern(last));
        let mut line = self.head(path);
        let names = self
            .names
            .iter()
            .map(|imported| symbols.text(imported.name));
        line.push_str(&imports::in_parentheses(&names.collect::<Vec<_>>()));
        if let Some(binding) = self.binding.filter(|_| self.binding != text(&self.path)) {
            line.push_str(" as ");
            line.push_str(&symbols.text(binding));
        }
        line
    }

    /// The start of the import with `path` in place of its own path: `pub import domain/order`.
    pub(crate) fn head(&self, path: &str) -> String {
        imports::head(self.visibility, path)
    }
}

impl Item {
    /// Whether the compiler writes it, because of `deriving` (TYP-24).
    #[must_use]
    pub fn is_derived(&self) -> bool {
        self.derived.is_some()
    }

    /// Whether it is another function of an implementation that the compiler writes, such as `shape`
    /// of `Decode`. What its types lack, the first function lacks too.
    #[must_use]
    pub fn is_further_derived(&self) -> bool {
        self.derived
            .is_some_and(|function| function != DerivedFunction::Main)
    }

    /// The variants that code in the file `from` can use (MOD-14).
    #[must_use]
    pub fn variants(&self, from: FileId) -> &[Symbol] {
        if let ItemKind::Type(TypeShape::Sum(variants), _) = &self.kind
            && self.is_open_to(from)
        {
            variants
        } else {
            &[]
        }
    }

    /// Whether this is an alias, as in `type Status = shared.Status` (TYP-13). What it stands for
    /// is only known after names are resolved.
    pub(crate) fn is_alias(&self) -> bool {
        matches!(
            self.kind,
            ItemKind::Type(TypeShape::Other, Abstraction::Transparent)
        )
    }

    /// Whether the name of this type creates its values in the file `from`, as for a record.
    pub(crate) fn is_created_by_name(&self, from: FileId) -> bool {
        let shape = matches!(
            self.kind,
            ItemKind::Type(TypeShape::Record | TypeShape::Other, _)
        );
        shape && self.is_open_to(from)
    }

    /// Whether code can refer to this declaration by its name alone.
    #[must_use]
    pub fn has_own_name(&self) -> bool {
        // `Notes.through` is found only through its effect (EXP-40).
        if self.written_for.is_some() && self.kind == ItemKind::Function {
            return false;
        }
        match self.kind {
            ItemKind::Impl
            | ItemKind::TraitFunction { .. }
            | ItemKind::ImplFunction
            | ItemKind::Test => false,
            ItemKind::Function
            | ItemKind::ExternFunction(_)
            | ItemKind::Const
            | ItemKind::Type(..)
            | ItemKind::BuiltIn(_)
            | ItemKind::Trait
            | ItemKind::TraitAlias
            | ItemKind::Effect(_)
            | ItemKind::EffectAlias => true,
        }
    }

    /// Whether code in the file `from` can see what this type consists of (MOD-14).
    #[must_use]
    pub fn is_open_to(&self, from: FileId) -> bool {
        self.id.file == from || !matches!(self.kind, ItemKind::Type(_, Abstraction::Opaque))
    }
}

impl ItemTree {
    /// The first declaration called `name`.
    #[must_use]
    pub fn named(&self, name: Symbol) -> Option<&Item> {
        self.items.get(*self.positions.by_name.get(&name)?)
    }

    /// The declaration with this identity.
    #[must_use]
    pub fn item(&self, id: ItemId) -> Option<&Item> {
        self.items.get(*self.positions.by_id.get(&id)?)
    }
}

/// Lists the imports and declarations of a file.
pub fn item_tree(source: &ast::SourceFile, file: FileId, symbols: &SymbolTable) -> ItemTree {
    let items = source_map::declarations(source, file, symbols);
    item_tree_with(source, &items, file, symbols)
}

/// The same for a file whose declarations are known: `items`.
pub fn item_tree_with(
    source: &ast::SourceFile,
    items: &[Declaration],
    file: FileId,
    symbols: &SymbolTable,
) -> ItemTree {
    let nodes: Vec<_> = source.imports().collect();
    let numbers = Numbers::of_all(nodes.iter().map(AstNode::syntax));
    let imports = source
        .imports()
        .map(|import| lower_import(&import, &numbers, symbols));
    let lowered: Vec<_> = items.iter().map(|item| lower_item(item, symbols)).collect();
    ItemTree {
        imports_id: source_map::imports_id(file, symbols),
        imports: imports.collect(),
        positions: Positions::of(&lowered),
        items: lowered,
        other_names: other_names::all(items, symbols),
    }
}

fn lower_import(import: &ast::Import, numbers: &Numbers, symbols: &SymbolTable) -> Import {
    let alias = alias(import);
    let parts: Vec<_> = import
        .path()
        .filter(|part| Some(part) != alias.as_ref() && !is_as(part, alias.as_ref()))
        .collect();
    let visibility = visibility(import.visibility().as_ref());
    let last = parts.last().filter(|_| visibility == Visibility::Private);
    let binding = alias.as_ref().or(last);
    let path: Vec<_> = parts.iter().map(SyntaxToken::text).collect();
    let names = import.names().into_iter().flat_map(|list| list.names());
    Import {
        visibility,
        path: path.join("/"),
        binding: binding.map(|name| symbols.intern(name.text())),
        names: names
            .filter_map(|name| name.lower().or(name.upper()))
            .map(|name| ImportedName {
                name: symbols.intern(name.text()),
                node: numbers.of(name),
            })
            .collect(),
        node: numbers.of(import.syntax().clone()),
    }
}

/// The name after `as`. It is the only name in an import that follows another one directly.
fn alias(import: &ast::Import) -> Option<SyntaxToken> {
    let mut tokens =
        asterion_syntax::child_tokens(import.syntax()).filter(|token| !token.kind().is_trivia());
    let mut previous = SyntaxKind::Slash;
    let is_name = |kind| kind == SyntaxKind::LowerIdent;
    tokens.find(|token| {
        let follows_name = is_name(previous) && is_name(token.kind());
        previous = token.kind();
        follows_name
    })?;
    tokens.find(|token| is_name(token.kind()))
}

/// Whether `part` is the word `as` before `alias`.
fn is_as(part: &SyntaxToken, alias: Option<&SyntaxToken>) -> bool {
    let Some(alias) = alias else { return false };
    let mut before = iter::successors(alias.prev_token(), SyntaxToken::prev_token);
    before.find(|token| !token.kind().is_trivia()).as_ref() == Some(part)
}

fn lower_item(declaration: &Declaration, symbols: &SymbolTable) -> Item {
    let syntax = &declaration.syntax;
    let name = asterion_syntax::child_tokens(syntax.syntax()).find(|token| {
        matches!(
            token.kind(),
            SyntaxKind::LowerIdent | SyntaxKind::UpperIdent
        )
    });
    let number = |element: SyntaxElement| source_map::number_in(syntax.syntax(), &element);
    let text = if let ast::Item::Test(test) = syntax {
        test.name().map(|name| name.syntax().clone())
    } else {
        None
    };
    let derived = match &declaration.parent {
        Parent::Derived(derivation) => Some(derivation),
        Parent::File | Parent::ExternBlock(_) | Parent::Trait(..) | Parent::Impl(..) => None,
    };
    Item {
        id: declaration.id,
        visibility: match &declaration.parent {
            Parent::Trait(_, parent) => visibility(parent.visibility().as_ref()),
            Parent::File | Parent::ExternBlock(_) | Parent::Impl(..) => {
                visibility(syntax.visibility().as_ref())
            }
            Parent::Derived(_) => Visibility::Private,
        },
        kind: kind(declaration, symbols),
        name: match (derived, name, text) {
            (Some(derived), _, _) => number(derived.syntax.syntax().clone().into()),
            (None, Some(name), _) => number(name.into()),
            (None, None, Some(text)) => number(text.into()),
            (None, None, None) => NodeId::ROOT,
        },
        derived: derived.map(|derivation| derivation.function),
        written_for: declaration.origin.as_ref().map(|origin| origin.effect),
    }
}

fn kind(declaration: &Declaration, symbols: &SymbolTable) -> ItemKind {
    if let Parent::Derived(derivation) = &declaration.parent {
        return match derivation.implementation {
            Some(_) => ItemKind::ImplFunction,
            None => ItemKind::Impl,
        };
    }
    match &declaration.syntax {
        ast::Item::Fn(function) => match &declaration.parent {
            Parent::File | Parent::Derived(_) => ItemKind::Function,
            Parent::ExternBlock(block) => ItemKind::ExternFunction(foreign(block)),
            Parent::Trait(..) => ItemKind::TraitFunction {
                takes_self: function
                    .params()
                    .is_some_and(|params| params.self_param().is_some()),
            },
            Parent::Impl(..) => ItemKind::ImplFunction,
        },
        ast::Item::Extern(_) => ItemKind::Function,
        ast::Item::Const(_) => ItemKind::Const,
        ast::Item::TypeDecl(item) => type_kind(item, symbols),
        ast::Item::BuiltInType(item) => {
            let is_intrinsic = matches!(&declaration.parent, Parent::ExternBlock(block)
                if foreign(block) == Foreign::Intrinsic);
            let name = item.name().filter(|_| is_intrinsic);
            ItemKind::BuiltIn(name.and_then(|name| BuiltIn::named(name.text())))
        }
        ast::Item::Trait(item) if item.parts().is_some() => ItemKind::TraitAlias,
        ast::Item::Trait(_) => ItemKind::Trait,
        ast::Item::Effect(effect) if effect.alias().is_some() => ItemKind::EffectAlias,
        ast::Item::Effect(effect) => {
            let members = effect.members().into_iter();
            let names = members
                .flat_map(|list| list.functions())
                .filter_map(|operation| operation.name());
            ItemKind::Effect(names.map(|name| symbols.intern(name.text())).collect())
        }
        ast::Item::Impl(_) => ItemKind::Impl,
        ast::Item::Test(_) => ItemKind::Test,
    }
}

fn foreign(block: &ast::Extern) -> Foreign {
    let text = |part: Option<ast::StringLit>| part.and_then(|text| literals::plain_text(&text));
    match text(block.target()).as_deref() {
        Some("intrinsic") => Foreign::Intrinsic,
        Some("js") => Foreign::JavaScript(text(block.source())),
        Some(_) | None => Foreign::Other,
    }
}

fn type_kind(item: &ast::TypeDecl, symbols: &SymbolTable) -> ItemKind {
    let variants: Vec<_> = item.variants().collect();
    let shape = if !variants.is_empty() {
        let names = variants.iter().filter_map(ast::Variant::name);
        TypeShape::Sum(names.map(|name| symbols.intern(name.text())).collect())
    } else if item.fields().is_some() {
        TypeShape::Record
    } else {
        TypeShape::Other
    };
    let abstraction = if item.opaque().is_some() {
        Abstraction::Opaque
    } else {
        Abstraction::Transparent
    };
    ItemKind::Type(shape, abstraction)
}

fn visibility(visibility: Option<&ast::Visibility>) -> Visibility {
    let Some(visibility) = visibility else {
        return Visibility::Private;
    };
    let mut parts = visibility.syntax().children_with_tokens();
    if parts.any(|part| part.kind() == SyntaxKind::LParen) {
        Visibility::Package
    } else {
        Visibility::Public
    }
}
